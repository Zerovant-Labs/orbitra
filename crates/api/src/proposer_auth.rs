//! D-079(c): a proposer who is not the reserving operator signs a Soroban authorization entry for
//! `reserve(operator, intent)`. The server never takes an entry from a client: it rebuilds the entry
//! from the approved intent and accepts only a signature over exactly that.

use crate::auth::{
    base64_decode, base64_encode, format_utc_rfc3339, parse_json_body, sha256, ApiError, AuthState,
    Permission,
};
use crate::intents::{auth_intent_mutation, check_intent_access};
use crate::prep_r3::require_authorization_fresh;
use crate::treasury::{
    append_audit, json_private_response, lookup_idem, parse_rfc3339_utc_seconds, save_idem,
    serialize_json_str, state_conflict, BackendState, IntentAggregate,
};
use axum::{extract::Request, http::StatusCode, response::Response};
use orbitra_rail_common::{BoundIntent, PolicyState, ReservationState, Status};
use stellar_xdr::curr::{
    BytesM, Hash, HashIdPreimage, HashIdPreimageSorobanAuthorization, Int64, InvokeContractArgs,
    Limits, ReadXdr, ScAddress, ScBytes, ScMap, ScMapEntry, ScSymbol, ScVal, ScVec,
    SorobanAddressCredentials, SorobanAuthorizationEntry, SorobanAuthorizedFunction,
    SorobanAuthorizedInvocation, SorobanCredentials, VecM, WriteXdr,
};

/// Longest life of one authorization. Ledgers close about every 5 seconds.
const MAX_LIFE_SECS: u64 = 3600;
const LEDGER_SECS: u64 = 5;
const XDR_LIMIT: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ProposerAuth {
    pub digest: String,
    pub contract: String,
    pub operator: String,
    pub proposer: String,
    pub nonce: i64,
    pub expiration_ledger: u32,
    pub expires_at_secs: u64,
    /// Base64 of the 64 byte ed25519 signature; `None` until the proposer signs.
    pub signature: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    digest: String,
    #[serde(default)]
    signature: Option<String>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposerAuthorization {
    pub intent_id: String,
    pub digest: String,
    pub proposer: String,
    pub operator: String,
    pub contract: String,
    pub function: String,
    /// Base64 `HashIDPreimage`: what a wallet's `signAuthEntry` takes. Agents sign its SHA-256.
    pub preimage: String,
    pub signature_expiration_ledger: u32,
    pub expires_at: String,
    pub signed: bool,
}

/// The source account of `reserve`: an operator proposer signs once as source, else the first operator.
pub(crate) fn reserve_operator<'a>(
    operators: &'a [String],
    admins: &'a [String],
    proposer: &str,
) -> Option<&'a String> {
    operators
        .iter()
        .find(|o| *o == proposer)
        .or_else(|| operators.first())
        .or_else(|| admins.first())
}

fn address(raw: &str) -> Option<ScAddress> {
    let bytes = crate::rails::encode_sc_address(raw)?;
    match ScVal::from_xdr(bytes, Limits::len(XDR_LIMIT)).ok()? {
        ScVal::Address(a) => Some(a),
        _ => None,
    }
}

fn invocation(a: &ProposerAuth, bound: &BoundIntent) -> Option<SorobanAuthorizedInvocation> {
    let limits = Limits::len(XDR_LIMIT);
    let intent = crate::rails::encode_bound_intent_scval(bound)?;
    let args: VecM<ScVal> = vec![
        ScVal::Address(address(&a.operator)?),
        ScVal::from_xdr(intent, limits).ok()?,
    ]
    .try_into()
    .ok()?;
    Some(SorobanAuthorizedInvocation {
        function: SorobanAuthorizedFunction::ContractFn(InvokeContractArgs {
            contract_address: address(&a.contract)?,
            function_name: ScSymbol("reserve".try_into().ok()?),
            args,
        }),
        sub_invocations: VecM::default(),
    })
}

fn preimage(a: &ProposerAuth, bound: &BoundIntent) -> Option<Vec<u8>> {
    HashIdPreimage::SorobanAuthorization(HashIdPreimageSorobanAuthorization {
        network_id: Hash(orbitra_rail_cctp::message::stellar_testnet_network_hash()),
        nonce: a.nonce,
        signature_expiration_ledger: a.expiration_ledger,
        invocation: invocation(a, bound)?,
    })
    .to_xdr(Limits::len(XDR_LIMIT))
    .ok()
}

/// The proposer's public key and signature, only when the signature is theirs over this exact call.
fn verified(
    a: &ProposerAuth,
    bound: &BoundIntent,
    signature: &str,
) -> Option<([u8; 32], [u8; 64])> {
    let key = stellar_strkey::ed25519::PublicKey::from_string(&a.proposer)
        .ok()?
        .0;
    let sig: [u8; 64] = base64_decode(signature)?.try_into().ok()?;
    ed25519_dalek::VerifyingKey::from_bytes(&key)
        .ok()?
        .verify_strict(
            &sha256(&preimage(a, bound)?),
            &ed25519_dalek::Signature::from_bytes(&sig),
        )
        .ok()?;
    Some((key, sig))
}

/// Stored authorization still describes the call about to be prepared.
fn current(
    a: &ProposerAuth,
    agg: &IntentAggregate,
    contract: &str,
    operator: &str,
    now: u64,
) -> bool {
    a.digest == agg.intent.digest
        && a.contract == contract
        && a.operator == operator
        && a.proposer == agg.bound.proposer
        && now < a.expires_at_secs
}

/// The auth entries for a `reserve` whose proposer is not the source: the operator's source-account
/// entry and the proposer's signed one. `None` unless a current, valid signature is stored.
pub(crate) fn reserve_auth_entries(
    agg: &IntentAggregate,
    contract: &str,
    operator: &str,
    now: u64,
) -> Option<Vec<Vec<u8>>> {
    let a = agg.proposer_auth.as_ref()?;
    if !current(a, agg, contract, operator, now) {
        return None;
    }
    let (key, sig) = verified(a, &agg.bound, a.signature.as_deref()?)?;
    let root_invocation = invocation(a, &agg.bound)?;
    let bytes = |b: &[u8]| -> Option<ScVal> {
        Some(ScVal::Bytes(ScBytes(BytesM::try_from(b.to_vec()).ok()?)))
    };
    let field = |name: &str, val: ScVal| -> Option<ScMapEntry> {
        Some(ScMapEntry {
            key: ScVal::Symbol(ScSymbol(name.try_into().ok()?)),
            val,
        })
    };
    let map = ScMap(
        vec![
            field("public_key", bytes(&key)?)?,
            field("signature", bytes(&sig)?)?,
        ]
        .try_into()
        .ok()?,
    );
    let signed = SorobanAuthorizationEntry {
        credentials: SorobanCredentials::Address(SorobanAddressCredentials {
            address: address(&a.proposer)?,
            nonce: Int64::from(a.nonce),
            signature_expiration_ledger: a.expiration_ledger,
            signature: ScVal::Vec(Some(ScVec(vec![ScVal::Map(Some(map))].try_into().ok()?))),
        }),
        root_invocation: root_invocation.clone(),
    };
    let source = SorobanAuthorizationEntry {
        credentials: SorobanCredentials::SourceAccount,
        root_invocation,
    };
    [source, signed]
        .iter()
        .map(|e| e.to_xdr(Limits::len(XDR_LIMIT)).ok())
        .collect()
}

async fn latest_ledger(url: &str) -> Option<u32> {
    let url = url.trim();
    if !url.starts_with("https://") && !url.starts_with("http://127.0.0.1") {
        return None;
    }
    let resp: serde_json::Value = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .ok()?
        .post(url)
        .json(&serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "getLatestLedger"}))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    u32::try_from(resp.get("result")?.get("sequence")?.as_u64()?).ok()
}

/// The state in which `reserve` may be authorized. Returns the contract and the operator.
fn reservable(
    s: &crate::treasury::BackendStore,
    org_id: &str,
    intent_id: &str,
    digest: &str,
    now: u64,
    trace_id: &str,
) -> Result<(String, String), ApiError> {
    let conflict = || state_conflict(trace_id);
    let agg = check_intent_access(s, org_id, intent_id, trace_id)?;
    let t = s
        .treasuries
        .get(&agg.intent.treasury_id)
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    let policy = s
        .policies
        .get(&agg.intent.policy_id)
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    if digest != agg.intent.digest
        || agg.intent.status != Status::Authorized
        || agg
            .reservation
            .as_ref()
            .is_some_and(|r| r.state == ReservationState::Held)
        || t.treasury.paused
        || t.spend_suppressed
        || policy.policy.state != PolicyState::Active
        || now >= parse_rfc3339_utc_seconds(&agg.intent.deadline).unwrap_or(0)
    {
        return Err(conflict());
    }
    require_authorization_fresh(s, agg, now, false).map_err(|f| f.into_api(trace_id))?;
    let operator =
        reserve_operator(&t.operators, &t.admins, &agg.bound.proposer).ok_or_else(conflict)?;
    // An operator proposer signs `reserve` as its source account: there is nothing to authorize.
    if *operator == agg.bound.proposer {
        return Err(conflict());
    }
    Ok((t.treasury.contract.clone(), operator.clone()))
}

/// `POST /api/v1/intents/{intentId}/proposer-authorization`: without `signature` returns what to
/// sign (the same one while it is current); with it, verifies and stores the signature.
pub async fn proposer_authorization(
    auth: &AuthState,
    backend: &BackendState,
    intent_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    const OP: &str = "proposerAuthorization";
    let ctx = auth_intent_mutation(
        auth,
        backend,
        req,
        Permission::Proposer,
        intent_id,
        trace_id,
    )
    .await?;
    let body: Body = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, OP, trace_id)? {
        return Ok(cached);
    }
    if auth.mode != orbitra_rail_common::Mode::Testnet {
        return Err(ApiError::dependency_unavailable(trace_id));
    }
    let org = ctx.session.user.org_id.clone();
    let now = auth.now_secs();
    // Only a first request needs the ledger number.
    let ledger = if body.signature.is_none() {
        Some(
            latest_ledger(&backend.config.rails.soroban_rpc_url)
                .await
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?,
        )
    } else {
        None
    };

    let out = {
        let mut s = backend.store.write().expect("backend write lock");
        let (contract, operator) = reservable(&s, &org, intent_id, &body.digest, now, trace_id)?;
        let agg = s
            .intents
            .get(intent_id)
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        let stored = agg
            .proposer_auth
            .clone()
            .filter(|a| current(a, agg, &contract, &operator, now));
        let next = match (&body.signature, stored) {
            (None, Some(a)) => a,
            (None, None) => {
                let deadline = parse_rfc3339_utc_seconds(&agg.intent.deadline).unwrap_or(0);
                let life = deadline.saturating_sub(now).min(MAX_LIFE_SECS);
                let mut nonce = [0u8; 8];
                nonce.copy_from_slice(&auth.random_32()[..8]);
                ProposerAuth {
                    digest: agg.intent.digest.clone(),
                    contract,
                    operator,
                    proposer: agg.bound.proposer.clone(),
                    nonce: i64::from_be_bytes(nonce),
                    expiration_ledger: ledger
                        .unwrap_or(0)
                        .saturating_add(u32::try_from(life / LEDGER_SECS).unwrap_or(0)),
                    expires_at_secs: now.saturating_add(life),
                    signature: None,
                }
            }
            (Some(signature), Some(mut a)) => {
                if verified(&a, &agg.bound, signature).is_none() {
                    return Err(ApiError::policy_denied(trace_id));
                }
                a.signature = Some(signature.clone());
                a
            }
            // Nothing current was issued for this intent: a signature cannot be checked.
            (Some(_), None) => return Err(state_conflict(trace_id)),
        };
        let preimage = preimage(&next, &agg.bound)
            .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        let treasury_id = agg.intent.treasury_id.clone();
        let out = ProposerAuthorization {
            intent_id: intent_id.to_owned(),
            digest: next.digest.clone(),
            proposer: next.proposer.clone(),
            operator: next.operator.clone(),
            contract: next.contract.clone(),
            function: "reserve".to_owned(),
            preimage: base64_encode(&preimage),
            signature_expiration_ledger: next.expiration_ledger,
            expires_at: format_utc_rfc3339(next.expires_at_secs),
            signed: next.signature.is_some(),
        };
        if let Some(agg) = s.intents.get_mut(intent_id) {
            agg.proposer_auth = Some(next);
        }
        if body.signature.is_some() {
            let _ = append_audit(
                &mut s,
                &org,
                &treasury_id,
                &ctx.session.user.wallet,
                "intent.proposer_authorized",
                &out.digest,
                trace_id,
                &format_utc_rfc3339(now),
            );
        }
        out
    };
    let json = serialize_json_str(&out, trace_id).await?;
    save_idem(auth, backend, &ctx, OP, StatusCode::OK, json);
    Ok(json_private_response(StatusCode::OK, &out))
}
