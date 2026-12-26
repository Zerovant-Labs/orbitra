use std::time::Duration;

use axum::{
    extract::Request,
    http::{HeaderMap, StatusCode},
    response::Response,
};
use ed25519_dalek::{Signature as EdSignature, VerifyingKey as EdVerifyingKey};
use orbitra_rail_common::{Mode, NetworkId, Phase, Prepared};
use serde::{Deserialize, Serialize};
use stellar_strkey::ed25519::PublicKey as StrkeyPublicKey;
use stellar_xdr::curr::{
    DecoratedSignature, Hash, Limits, ReadXdr, SignatureHint, Transaction, TransactionEnvelope,
    TransactionSignaturePayload, TransactionSignaturePayloadTaggedTransaction, WriteXdr,
};

use crate::auth::{
    base64_encode, format_utc_rfc3339, hex_prefixed, is_valid_amount, is_valid_stellar_strkey,
    is_valid_uuid_v4, parse_json_body, sha256, ApiError, AuthState, Permission,
};
use crate::identity_r3::STELLAR_TESTNET_PASSPHRASE;
use crate::treasury::{
    auth_mutation, auth_read_fresh, check_treasury_exists, derive_scoped_hash,
    json_private_response, lookup_idem, parse_rfc3339_utc_seconds, save_idem, serialize_json_str,
    state_conflict, BackendState, BroadcastLeaseRecord, GovernanceAction, PreparationRecord,
    PREP_TTL_SECS,
};

const MAX_TX_XDR_BYTES: usize = 65_536;
const BROADCAST_LEASE_SECS: u64 = 120;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparationDetail {
    pub id: String,
    pub org_id: String,
    pub treasury_id: String,
    pub subject_id: String,
    pub phase: Phase,
    pub network: NetworkId,
    pub signer: String,
    pub unsigned: String,
    pub digest: String,
    pub status: String,
    pub expires_at: String,
    pub tx_hash: Option<String>,
    pub closed: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BroadcastRequest {
    pub signed_tx_xdr: String,
    pub network: NetworkId,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BroadcastResponse {
    pub preparation_id: String,
    pub tx_hash: String,
    pub status: String,
    pub rpc_status: Option<String>,
    pub next_step: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrepareFundingRequest {
    pub network: NetworkId,
    pub asset: String,
    pub amount: String,
    pub signer: String,
    pub until: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvelopeVerifyError {
    InvalidXdr,
    EnvelopeMismatch,
    InvalidSigner,
    MissingOrInvalidSignature,
}

fn tx_hash_bytes(tx: &Transaction, passphrase: &str) -> Result<[u8; 32], EnvelopeVerifyError> {
    let payload = TransactionSignaturePayload {
        network_id: Hash(sha256(passphrase.as_bytes())),
        tagged_transaction: TransactionSignaturePayloadTaggedTransaction::Tx(tx.clone()),
    };
    let raw = payload
        .to_xdr(Limits::len(MAX_TX_XDR_BYTES))
        .map_err(|_| EnvelopeVerifyError::InvalidXdr)?;
    Ok(sha256(&raw))
}

fn signature_matches_signer(
    sigs: &[DecoratedSignature],
    signer_pubkey: &[u8; 32],
    tx_hash: &[u8; 32],
) -> bool {
    let Ok(vk) = EdVerifyingKey::from_bytes(signer_pubkey) else {
        return false;
    };
    let mut hint = [0u8; 4];
    hint.copy_from_slice(&signer_pubkey[28..32]);
    let expected_hint = SignatureHint(hint);
    sigs.iter().any(|ds| {
        if ds.hint != expected_hint {
            return false;
        }
        let Ok(sig_bytes) = <[u8; 64]>::try_from(ds.signature.0.as_slice()) else {
            return false;
        };
        let sig = EdSignature::from_bytes(&sig_bytes);
        vk.verify_strict(tx_hash, &sig).is_ok()
    })
}

pub fn verify_signed_soroban_envelope(
    unsigned_b64: &str,
    signed_b64: &str,
    expected_signer_g: &str,
    passphrase: &str,
) -> Result<[u8; 32], EnvelopeVerifyError> {
    let signer_pk = StrkeyPublicKey::from_string(expected_signer_g)
        .map_err(|_| EnvelopeVerifyError::InvalidSigner)?
        .0;
    let limits = Limits::len(MAX_TX_XDR_BYTES);
    let unsigned_env = TransactionEnvelope::from_xdr_base64(unsigned_b64, limits.clone())
        .map_err(|_| EnvelopeVerifyError::InvalidXdr)?;
    let signed_env = TransactionEnvelope::from_xdr_base64(signed_b64, limits)
        .map_err(|_| EnvelopeVerifyError::InvalidXdr)?;
    let (TransactionEnvelope::Tx(u_v1), TransactionEnvelope::Tx(s_v1)) = (unsigned_env, signed_env)
    else {
        return Err(EnvelopeVerifyError::EnvelopeMismatch);
    };
    if u_v1.tx != s_v1.tx {
        return Err(EnvelopeVerifyError::EnvelopeMismatch);
    }
    if s_v1.signatures.is_empty() {
        return Err(EnvelopeVerifyError::MissingOrInvalidSignature);
    }
    let tx_hash = tx_hash_bytes(&s_v1.tx, passphrase)?;
    if !signature_matches_signer(&s_v1.signatures, &signer_pk, &tx_hash) {
        return Err(EnvelopeVerifyError::MissingOrInvalidSignature);
    }
    Ok(tx_hash)
}

pub async fn get_preparation(
    auth: &AuthState,
    backend: &BackendState,
    preparation_id: &str,
    headers: &HeaderMap,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Signer, false, trace_id).await?;
    if !is_valid_uuid_v4(preparation_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if let Some(pg) = &backend.pg {
        let detail = pg
            .get_preparation_pg(&session.user.org_id, preparation_id, auth.now_secs())
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        return Ok(json_private_response(StatusCode::OK, &detail));
    }
    let detail = {
        let s = backend.store.read().expect("backend read lock");
        let prep = s
            .preparations
            .get(preparation_id)
            .filter(|p| p.org_id == session.user.org_id)
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        let status = s
            .broadcast_leases
            .get(preparation_id)
            .map(|l| l.state.clone())
            .unwrap_or_else(|| {
                if prep.closed && prep.tx_hash.is_some() {
                    "SUBMITTED".to_owned()
                } else if auth.now_secs() > prep.expires_at_secs {
                    "EXPIRED".to_owned()
                } else {
                    "PREPARED".to_owned()
                }
            });
        PreparationDetail {
            id: prep.id.clone(),
            org_id: prep.org_id.clone(),
            treasury_id: prep.treasury_id.clone(),
            subject_id: prep.subject_id.clone(),
            phase: prep.phase.clone(),
            network: prep.network.clone(),
            signer: prep.signer.clone(),
            unsigned: prep.unsigned_b64.clone(),
            digest: prep.digest.clone(),
            status,
            expires_at: prep.expires_at.clone(),
            tx_hash: prep.tx_hash.clone(),
            closed: prep.closed,
        }
    };
    Ok(json_private_response(StatusCode::OK, &detail))
}

pub async fn broadcast_preparation(
    auth: &AuthState,
    backend: &BackendState,
    preparation_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(auth, backend, req, Permission::Signer, true, None, trace_id).await?;
    if !is_valid_uuid_v4(preparation_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let body: BroadcastRequest = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if body.network != NetworkId::StellarTestnet
        || body.signed_tx_xdr.trim().is_empty()
        || body.signed_tx_xdr.len() > MAX_TX_XDR_BYTES
    {
        return Err(ApiError::invalid_request(trace_id));
    }

    let now = auth.now_secs();
    let now_str = format_utc_rfc3339(now);
    let body_hash_hex = hex_prefixed(&ctx.fingerprint);
    let idem_key = ctx
        .idem_key
        .as_deref()
        .ok_or_else(|| ApiError::invalid_request(trace_id))?;

    // The deposit cap is read again right before a burn leaves. A preparation that was already
    // broadcast skips this, so its replay is unchanged; `submit` only records and is never gated.
    let unsent_dispatch = {
        let s = backend.store.read().expect("backend read lock");
        s.preparations
            .get(preparation_id)
            .filter(|p| {
                p.org_id == ctx.session.user.org_id
                    && p.phase == Phase::Dispatch
                    && p.tx_hash.is_none()
            })
            .map(|p| p.subject_id.clone())
            .filter(|id| s.intents.contains_key(id))
    };
    if let Some(intent_id) = unsent_dispatch {
        crate::intents::require_intent_capacity(
            backend,
            &ctx.session.user.org_id,
            &intent_id,
            trace_id,
        )
        .await?;
    }

    // AUD-002: When PostgreSQL is attached, run 3-step durable transactional dispatch:
    // Step 1: atomic claim + outbox + idempotency COMMIT before RPC.
    // Step 2: unlocked single RPC call (0 retries).
    // Step 3: direct PG outcome COMMIT regardless of HTTP status (202/422/502).
    if let Some(pg) = &backend.pg {
        let prep = pg
            .fetch_preparation_for_broadcast_pg(&ctx.session.user.org_id, preparation_id)
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        // NULL: the treasury is still being created (no grant can exist yet) or the row is quarantined
        // (never PREPARED, so the claim below refuses it).
        if let Some(treasury_id) = &prep.treasury_id {
            crate::b02::check_write(
                Some(backend),
                &ctx.session.user.org_id,
                &ctx.session.user.id,
                treasury_id,
                trace_id,
            )
            .await?;
        }
        if prep.network != NetworkId::StellarTestnet {
            return Err(state_conflict(trace_id));
        }
        if ctx.session.user.wallet != prep.signer {
            return Err(ApiError::forbidden(trace_id));
        }
        let tx_hash_raw = verify_signed_soroban_envelope(
            &prep.unsigned_b64,
            body.signed_tx_xdr.trim(),
            &prep.signer,
            STELLAR_TESTNET_PASSPHRASE,
        )
        .map_err(|_| ApiError::invalid_proof(trace_id))?;
        let tx_hash_hex = hex_prefixed(&tx_hash_raw);
        let signed_sha = hex_prefixed(&sha256(body.signed_tx_xdr.trim().as_bytes()));
        let lease_id = auth.new_uuid();
        let job_id = auth.new_uuid();
        let idem_id = auth.new_uuid();

        let claim = pg
            .claim_broadcast_lease_tx(
                &ctx.session.user.org_id,
                preparation_id,
                &ctx.session.user.id,
                &ctx.session.user.wallet,
                "stellar:testnet",
                &tx_hash_hex,
                &signed_sha,
                &lease_id,
                BROADCAST_LEASE_SECS as i64,
                &job_id,
                &idem_id,
                idem_key,
                &body_hash_hex,
                now,
            )
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
        match claim {
            crate::pg::BroadcastClaimOutcome::IdemReplay {
                http_status,
                body_json,
            } => {
                let st = StatusCode::from_u16(http_status).unwrap_or(StatusCode::OK);
                let mut resp = Response::builder()
                    .status(st)
                    .header(axum::http::header::CONTENT_TYPE, "application/json")
                    .body(axum::body::Body::from(body_json))
                    .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
                crate::auth::apply_private_headers(resp.headers_mut());
                return Ok(resp);
            }
            crate::pg::BroadcastClaimOutcome::IdemConflict => {
                return Err(ApiError::idempotency_mismatch(trace_id));
            }
            crate::pg::BroadcastClaimOutcome::NotFound => {
                return Err(ApiError::not_found(trace_id));
            }
            crate::pg::BroadcastClaimOutcome::Forbidden => {
                return Err(ApiError::forbidden(trace_id));
            }
            crate::pg::BroadcastClaimOutcome::Conflict => {
                return Err(state_conflict(trace_id));
            }
            crate::pg::BroadcastClaimOutcome::Frozen => {
                return Err(crate::b04::deny(
                    "ROUTE_FROZEN",
                    "The route is frozen by a preauthorized defense.",
                    trace_id,
                ));
            }
            crate::pg::BroadcastClaimOutcome::Claimed { .. } => {}
        }

        let rpc_url = backend.config.rails.soroban_rpc_url.trim().to_owned();
        let rpc_outcome = send_soroban_tx(&rpc_url, body.signed_tx_xdr.trim()).await;
        let (http_status, out_state, rpc_status, rpc_err_code, next_step, close_prep) =
            classify_broadcast_outcome(rpc_outcome);

        let body_out = BroadcastResponse {
            preparation_id: preparation_id.to_owned(),
            tx_hash: tx_hash_hex.clone(),
            status: out_state.to_owned(),
            rpc_status: rpc_status.clone(),
            next_step,
        };
        let resp_json = serialize_json_str(&body_out, trace_id).await?;
        let outcome_res = pg
            .record_broadcast_outcome_tx(
                &ctx.session.user.org_id,
                preparation_id,
                &ctx.session.user.id,
                idem_key,
                &tx_hash_hex,
                out_state,
                rpc_status.as_deref(),
                rpc_err_code.as_deref(),
                close_prep,
                http_status.as_u16() as i32,
                &resp_json,
            )
            .await;

        let (final_http_status, final_body_out, final_state, final_err_code, final_close_prep) =
            if outcome_res.is_ok() {
                (http_status, body_out, out_state, rpc_err_code, close_prep)
            } else {
                // Fail closed if durable outcome persistence failed AFTER RPC dispatch:
                // claim_broadcast_lease_tx already persisted LEASED + tx_hash, so attempt
                // bounded SUBMISSION_UNKNOWN persistence without closing and return 502.
                let fallback_out = BroadcastResponse {
                    preparation_id: preparation_id.to_owned(),
                    tx_hash: tx_hash_hex.clone(),
                    status: "SUBMISSION_UNKNOWN".to_owned(),
                    rpc_status: rpc_status.clone(),
                    next_step: Some(
                        "Do not send again. Broadcast outcome persistence failed after RPC dispatch; durable lease remains locked."
                            .to_owned(),
                    ),
                };
                if let Ok(fallback_json) = serde_json::to_string(&fallback_out) {
                    let _ = pg
                        .record_broadcast_outcome_tx(
                            &ctx.session.user.org_id,
                            preparation_id,
                            &ctx.session.user.id,
                            idem_key,
                            &tx_hash_hex,
                            "SUBMISSION_UNKNOWN",
                            rpc_status.as_deref(),
                            Some("PG_OUTCOME_PERSIST_FAILED"),
                            false,
                            StatusCode::BAD_GATEWAY.as_u16() as i32,
                            &fallback_json,
                        )
                        .await;
                }
                (
                    StatusCode::BAD_GATEWAY,
                    fallback_out,
                    "SUBMISSION_UNKNOWN",
                    Some("PG_OUTCOME_PERSIST_FAILED".to_owned()),
                    false,
                )
            };

        // Best-effort memory mirror for single-instance reads (PG remains authoritative).
        if let Ok(mut s) = backend.store.write() {
            let updated_at = format_utc_rfc3339(auth.now_secs());
            let lease_exp = format_utc_rfc3339(now.saturating_add(BROADCAST_LEASE_SECS));
            s.broadcast_leases.insert(
                preparation_id.to_owned(),
                BroadcastLeaseRecord {
                    id: lease_id,
                    org_id: ctx.session.user.org_id.clone(),
                    preparation_id: preparation_id.to_owned(),
                    signer_user_id: ctx.session.user.id.clone(),
                    network: NetworkId::StellarTestnet,
                    tx_hash: Some(tx_hash_hex.clone()),
                    signed_xdr_sha256: signed_sha,
                    state: final_state.to_owned(),
                    leased_at: now_str.clone(),
                    lease_expires_at: lease_exp,
                    rpc_status,
                    rpc_error_code: final_err_code,
                    updated_at,
                },
            );
            if let Some(p) = s.preparations.get_mut(preparation_id) {
                p.tx_hash = Some(tx_hash_hex);
                if final_close_prep {
                    p.closed = true;
                }
            }
        }
        return Ok(json_private_response(final_http_status, &final_body_out));
    }

    crate::b02::check_preparation_write(backend, &ctx.session.user, preparation_id, trace_id)
        .await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "broadcastPreparation", trace_id)? {
        return Ok(cached);
    }
    let (unsigned_b64, expected_signer, expires_at_secs) = {
        let s = backend.store.read().expect("backend read lock");
        let prep = s
            .preparations
            .get(preparation_id)
            .filter(|p| p.org_id == ctx.session.user.org_id)
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        if prep.network != NetworkId::StellarTestnet || prep.closed {
            return Err(state_conflict(trace_id));
        }
        if s.broadcast_leases.contains_key(preparation_id) {
            return Err(state_conflict(trace_id));
        }
        (
            prep.unsigned_b64.clone(),
            prep.signer.clone(),
            prep.expires_at_secs,
        )
    };
    if now > expires_at_secs {
        return Err(state_conflict(trace_id));
    }
    if ctx.session.user.wallet != expected_signer {
        return Err(ApiError::forbidden(trace_id));
    }

    let tx_hash_raw = verify_signed_soroban_envelope(
        &unsigned_b64,
        body.signed_tx_xdr.trim(),
        &expected_signer,
        STELLAR_TESTNET_PASSPHRASE,
    )
    .map_err(|_| ApiError::invalid_proof(trace_id))?;
    let tx_hash_hex = hex_prefixed(&tx_hash_raw);
    let signed_sha = hex_prefixed(&sha256(body.signed_tx_xdr.trim().as_bytes()));
    let lease_id = auth.new_uuid();
    let lease_expires_at = format_utc_rfc3339(now.saturating_add(BROADCAST_LEASE_SECS));

    // Acquire single-use lease before invoking external RPC.
    {
        let mut s = backend.store.write().expect("backend write lock");
        if s.broadcast_leases.contains_key(preparation_id) {
            return Err(state_conflict(trace_id));
        }
        s.broadcast_leases.insert(
            preparation_id.to_owned(),
            BroadcastLeaseRecord {
                id: lease_id,
                org_id: ctx.session.user.org_id.clone(),
                preparation_id: preparation_id.to_owned(),
                signer_user_id: ctx.session.user.id.clone(),
                network: NetworkId::StellarTestnet,
                tx_hash: Some(tx_hash_hex.clone()),
                signed_xdr_sha256: signed_sha,
                state: "LEASED".to_owned(),
                leased_at: now_str.clone(),
                lease_expires_at,
                rpc_status: None,
                rpc_error_code: None,
                updated_at: now_str.clone(),
            },
        );
    }

    let rpc_url = backend.config.rails.soroban_rpc_url.trim().to_owned();
    let rpc_outcome = send_soroban_tx(&rpc_url, body.signed_tx_xdr.trim()).await;
    let updated_at = format_utc_rfc3339(auth.now_secs());

    let (http_status, out_state, rpc_status, rpc_err_code, next_step, close_prep) =
        classify_broadcast_outcome(rpc_outcome);

    {
        let mut s = backend.store.write().expect("backend write lock");
        if let Some(lease) = s.broadcast_leases.get_mut(preparation_id) {
            lease.state = out_state.to_owned();
            lease.rpc_status = rpc_status.clone();
            lease.rpc_error_code = rpc_err_code;
            lease.updated_at = updated_at;
        }
        if let Some(prep) = s.preparations.get_mut(preparation_id) {
            prep.tx_hash = Some(tx_hash_hex.clone());
            if close_prep {
                prep.closed = true;
            }
        }
    }

    let body_out = BroadcastResponse {
        preparation_id: preparation_id.to_owned(),
        tx_hash: tx_hash_hex,
        status: out_state.to_owned(),
        rpc_status,
        next_step,
    };
    let resp_json = serialize_json_str(&body_out, trace_id).await?;
    // With a database the broadcast claim already holds this key and replays it.
    if backend.pg.is_none() {
        save_idem(
            auth,
            backend,
            &ctx,
            "broadcastPreparation",
            http_status,
            resp_json,
        );
    }
    Ok(json_private_response(http_status, &body_out))
}

fn classify_broadcast_outcome(
    rpc_outcome: Result<String, ()>,
) -> (
    StatusCode,
    &'static str,
    Option<String>,
    Option<String>,
    Option<String>,
    bool,
) {
    match rpc_outcome {
        Ok(status_str) => {
            let upper = status_str.to_ascii_uppercase();
            if upper == "ERROR" {
                // Definitive RPC admission rejection (zero ledger execution).
                (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "FAILED_SOURCE",
                    Some(upper),
                    Some("RPC_ERROR".to_owned()),
                    Some("Inspect simulation error and request a fresh preparation.".to_owned()),
                    true,
                )
            } else if upper == "PENDING" || upper == "SUCCESS" {
                (
                    StatusCode::ACCEPTED,
                    "SUBMITTED",
                    Some(upper),
                    None,
                    Some(
                        "Transaction accepted by RPC; awaiting independent finality observation."
                            .to_owned(),
                    ),
                    true,
                )
            } else {
                // DUPLICATE, TRY_AGAIN_LATER, and unrecognized statuses remain ambiguous (AUD-002).
                (
                    StatusCode::BAD_GATEWAY,
                    "SUBMISSION_UNKNOWN",
                    Some(upper),
                    Some("RPC_AMBIGUOUS_STATUS".to_owned()),
                    Some("Do not send again. Checking the original transaction.".to_owned()),
                    false,
                )
            }
        }
        Err(_) => (
            StatusCode::BAD_GATEWAY,
            "SUBMISSION_UNKNOWN",
            None,
            Some("RPC_TRANSPORT_UNKNOWN".to_owned()),
            Some("Do not send again. Checking the original transaction.".to_owned()),
            false,
        ),
    }
}

async fn send_soroban_tx(rpc_url: &str, signed_xdr_b64: &str) -> Result<String, ()> {
    if !rpc_url.starts_with("https://") && !rpc_url.starts_with("http://127.0.0.1") {
        return Err(());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| ())?;
    let payload = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "sendTransaction",
        "params": { "transaction": signed_xdr_b64 }
    });
    let resp = client
        .post(rpc_url)
        .json(&payload)
        .send()
        .await
        .map_err(|_| ())?;
    if !resp.status().is_success() {
        return Err(());
    }
    let json: serde_json::Value = resp.json().await.map_err(|_| ())?;
    if json.get("error").is_some_and(|e| !e.is_null()) {
        return Err(());
    }
    let status = json
        .get("result")
        .and_then(|r| r.get("status"))
        .and_then(|v| v.as_str())
        .ok_or(())?;
    Ok(status.to_owned())
}

pub async fn prepare_funding(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Admin,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let t_row = check_treasury_exists(backend, &ctx.session.user.org_id, treasury_id, trace_id)?;
    let body: PrepareFundingRequest =
        parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "prepareFunding", trace_id)? {
        return Ok(cached);
    }
    if body.network != NetworkId::StellarTestnet
        || body.asset.trim().is_empty()
        || !is_valid_amount(&body.amount, true)
        || !is_valid_stellar_strkey(&body.signer, 'G')
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    let now = auth.now_secs();
    let expires_at_secs = match &body.until {
        Some(raw) => {
            let parsed =
                parse_rfc3339_utc_seconds(raw).map_err(|_| ApiError::invalid_request(trace_id))?;
            if parsed <= now {
                return Err(ApiError::invalid_request(trace_id));
            }
            parsed
        }
        None => now.saturating_add(PREP_TTL_SECS),
    };
    let prep_id = auth.new_uuid();
    let nonce = hex_prefixed(&sha256(
        format!("FUND:{treasury_id}:{prep_id}:{}", body.amount).as_bytes(),
    ));
    let digest_raw = sha256(
        &[
            b"ORBITRA/APPROVE_FUNDING/1\0".as_slice(),
            ctx.session.user.org_id.as_bytes(),
            b"\0",
            treasury_id.as_bytes(),
            b"\0",
            t_row.treasury.contract.as_bytes(),
            b"\0",
            body.asset.as_bytes(),
            b"\0",
            body.amount.as_bytes(),
            b"\0",
            nonce.as_bytes(),
        ]
        .concat(),
    );
    let digest = derive_scoped_hash(
        b"ORBITRA/APPROVE_FUNDING/1",
        &[
            &ctx.session.user.org_id,
            treasury_id,
            &t_row.treasury.contract,
            &body.asset,
            &body.amount,
            &nonce,
        ],
    );
    let unsigned_b64 = if auth.mode == Mode::Testnet {
        // Attempt real Soroban RPC simulation for TreasuryPolicy::approve_funding.
        // Fails closed (503) when RPC URL, contract StrKey, or simulation is unavailable.
        let admin_sc = crate::rails::encode_sc_address(&body.signer)
            .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        let digest_sc = crate::rails::encode_sc_bytes(&digest_raw);
        let until_sc = crate::rails::encode_sc_u64(expires_at_secs);
        crate::rails::try_prepare_soroban_invoke_xdr(
            &backend.config.rails.soroban_rpc_url,
            &body.signer,
            &t_row.treasury.contract,
            "approve_funding",
            &[admin_sc, digest_sc, until_sc],
        )
        .await
        .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?
    } else {
        base64_encode(
            format!(
                "LOCAL_SIM:APPROVE_FUNDING:{}:{}:{}:{}",
                t_row.treasury.contract, body.asset, body.amount, digest
            )
            .as_bytes(),
        )
    };
    let expires_at = format_utc_rfc3339(expires_at_secs);
    let prepared = Prepared {
        id: prep_id.clone(),
        phase: Phase::Approve,
        network: NetworkId::StellarTestnet,
        signer: body.signer.clone(),
        unsigned: unsigned_b64.clone(),
        digest: digest.clone(),
        expires_at: expires_at.clone(),
    };
    {
        let mut s = backend.store.write().expect("backend write lock");
        let nkey = (
            "stellar:testnet".to_owned(),
            body.signer.clone(),
            nonce.clone(),
        );
        if !s.active_nonces.insert(nkey) {
            return Err(state_conflict(trace_id));
        }
        s.preparations.insert(
            prep_id.clone(),
            PreparationRecord {
                id: prep_id.clone(),
                org_id: ctx.session.user.org_id.clone(),
                subject_id: treasury_id.to_owned(),
                treasury_id: treasury_id.to_owned(),
                phase: Phase::Approve,
                signer: body.signer.clone(),
                network: NetworkId::StellarTestnet,
                nonce,
                digest: digest.clone(),
                unsigned_b64,
                expires_at,
                expires_at_secs,
                tx_hash: None,
                closed: false,
                projection_state: "UNAPPLIED".to_owned(),
                verified_observation_id: None,
                quarantine_reason: None,
                reserved_subject_id: None,
                action: GovernanceAction::ApproveFunding {
                    treasury_id: treasury_id.to_owned(),
                    contract: t_row.treasury.contract,
                    asset: body.asset,
                    amount: body.amount,
                    network: body.network,
                    funding_digest: digest,
                    signer: body.signer,
                    until: expires_at_secs,
                },
            },
        );
    }
    auth.seed_preparation(&ctx.session.user.org_id, treasury_id, &prep_id);
    let resp_json = serialize_json_str(&prepared, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "prepareFunding",
        StatusCode::OK,
        resp_json,
    );
    Ok(json_private_response(StatusCode::OK, &prepared))
}

// ---- A62: fail-closed guards at quote, approval and preparation (SET-08/09, RISK-09/11, GOV-09) ----

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuardFailure {
    QuoteExpired,
    ChecksUnavailable,
    TrustlineMissing,
    NotAuthorized,
    Frozen,
    InsufficientRoom,
    FeeOverCap,
    NilGrant,
    GrantInactive,
    Stale(&'static str),
    PayloadMismatch(&'static str),
}

impl GuardFailure {
    pub fn code(&self) -> String {
        match self {
            Self::QuoteExpired => "QUOTE_EXPIRED".to_owned(),
            Self::ChecksUnavailable => "CHECKS_UNAVAILABLE".to_owned(),
            Self::TrustlineMissing => "TRUSTLINE_MISSING".to_owned(),
            Self::NotAuthorized => "TRUSTLINE_NOT_AUTHORIZED".to_owned(),
            Self::Frozen => "TRUSTLINE_FROZEN".to_owned(),
            Self::InsufficientRoom => "TRUSTLINE_LIMIT_ROOM".to_owned(),
            Self::FeeOverCap => "FEE_OVER_CAP".to_owned(),
            Self::NilGrant => "GRANT_NIL".to_owned(),
            Self::GrantInactive => "GRANT_INACTIVE".to_owned(),
            Self::Stale(w) => format!("STALE_{}", w.to_ascii_uppercase()),
            Self::PayloadMismatch(w) => format!("PAYLOAD_MISMATCH_{}", w.to_ascii_uppercase()),
        }
    }

    pub fn into_api(self, trace_id: &str) -> ApiError {
        match self {
            Self::QuoteExpired => crate::treasury::stale_quote(trace_id),
            Self::ChecksUnavailable => ApiError::dependency_unavailable(trace_id),
            Self::Stale(_) | Self::GrantInactive => state_conflict(trace_id),
            _ => ApiError::policy_denied(trace_id),
        }
    }
}

/// SET-08: what the wallet user sees before signing. No envelope exists when this fails.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QuotePreflight {
    pub age_secs: u64,
    pub remaining_secs: u64,
    pub fee: u128,
    /// Gross minus fee: the destination amount this quote can guarantee.
    pub destination_delta: u128,
    pub unavailable_checks: Vec<&'static str>,
}

pub fn quote_preflight(
    quote: &orbitra_rail_common::Quote,
    now: u64,
    ttl_secs: u64,
    simulation_available: bool,
) -> Result<QuotePreflight, GuardFailure> {
    let expires =
        parse_rfc3339_utc_seconds(&quote.expires_at).map_err(|_| GuardFailure::QuoteExpired)?;
    if now >= expires {
        return Err(GuardFailure::QuoteExpired);
    }
    if !simulation_available {
        return Err(GuardFailure::ChecksUnavailable);
    }
    let gross: u128 = quote
        .gross
        .parse()
        .map_err(|_| GuardFailure::QuoteExpired)?;
    let fee: u128 = quote.fee.parse().map_err(|_| GuardFailure::QuoteExpired)?;
    let remaining = expires - now;
    Ok(QuotePreflight {
        age_secs: ttl_secs.saturating_sub(remaining),
        remaining_secs: remaining,
        fee,
        destination_delta: gross.checked_sub(fee).ok_or(GuardFailure::FeeOverCap)?,
        unavailable_checks: Vec::new(),
    })
}

/// SET-09: provider and sponsor fees reconcile separately under one signed cap. Gas is never a component.
pub fn check_fee_components(
    gross: u128,
    provider: u128,
    sponsor: u128,
    signed_cap: u128,
) -> Result<u128, GuardFailure> {
    let total = provider
        .checked_add(sponsor)
        .ok_or(GuardFailure::FeeOverCap)?;
    if total > signed_cap || total >= gross {
        return Err(GuardFailure::FeeOverCap);
    }
    Ok(total)
}

/// RISK-09 inputs read from the destination trustline and its issuer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DestinationAssetState {
    pub trustline_exists: bool,
    pub authorized: bool,
    /// Trustline limit minus current balance.
    pub limit_room: u128,
    /// Issuer can freeze (AUTH_REVOCABLE). Capability only.
    pub freeze_capable: bool,
    /// Trustline is currently frozen or deauthorized to maintain liabilities.
    pub freeze_active: bool,
    /// Issuer can claw back (AUTH_CLAWBACK_ENABLED). Capability only.
    pub clawback_capable: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DestinationRestrictions {
    pub freeze_capable: bool,
    pub clawback_capable: bool,
}

pub fn check_destination_asset(
    st: &DestinationAssetState,
    amount: u128,
) -> Result<DestinationRestrictions, GuardFailure> {
    if !st.trustline_exists {
        return Err(GuardFailure::TrustlineMissing);
    }
    if st.freeze_active {
        return Err(GuardFailure::Frozen);
    }
    if !st.authorized {
        return Err(GuardFailure::NotAuthorized);
    }
    if st.limit_room < amount {
        return Err(GuardFailure::InsufficientRoom);
    }
    Ok(DestinationRestrictions {
        freeze_capable: st.freeze_capable,
        clawback_capable: st.clawback_capable,
    })
}

/// RISK-11: the exact fields a wallet payload must carry, taken from the approved intent.
pub struct PayloadExpectation<'a> {
    pub bound: &'a orbitra_rail_common::BoundIntent,
    pub quote: &'a orbitra_rail_common::Quote,
    pub intent: &'a orbitra_rail_common::Intent,
    pub signer: &'a str,
    pub treasury_contract: &'a str,
    /// Soroban entrypoint for Stellar-source payloads.
    pub soroban_method: &'a str,
}

fn mism(w: &'static str) -> GuardFailure {
    GuardFailure::PayloadMismatch(w)
}

fn json_str<'a>(v: &'a serde_json::Value, k: &'static str) -> Result<&'a str, GuardFailure> {
    v.get(k).and_then(|x| x.as_str()).ok_or_else(|| mism(k))
}

fn verify_evm_envelope(
    v: &serde_json::Value,
    e: &PayloadExpectation<'_>,
) -> Result<(), GuardFailure> {
    use orbitra_rail_cctp::message::{SEPOLIA_MESSENGER, SEPOLIA_USDC_ERC20};
    let b = e.bound;
    let eq = |k: &'static str, want: &str| -> Result<(), GuardFailure> {
        if json_str(v, k)? == want {
            Ok(())
        } else {
            Err(mism(k))
        }
    };
    if b.chain_id != crate::identity_r3::SEPOLIA_CHAIN_ID {
        return Err(mism("chainId"));
    }
    eq("network", "eip155:11155111")?;
    eq(
        "chainId",
        &format!("0x{:x}", crate::identity_r3::SEPOLIA_CHAIN_ID),
    )?;
    eq("value", "0x0")?;
    if !json_str(v, "signer")?.eq_ignore_ascii_case(e.signer) {
        return Err(mism("signer"));
    }
    eq("digest", &e.intent.digest)?;
    eq("recipient", &e.quote.beneficiary)?;
    eq("gross", &b.gross.to_string())?;
    eq("minimum", &b.minimum.to_string())?;
    eq("feeCap", &b.fee_cap.to_string())?;
    eq("nonce", &hex_prefixed(&b.nonce))?;
    eq("deadline", &e.intent.deadline)?;
    let to = json_str(v, "to")?;
    if json_str(v, "contractTarget")? != to {
        return Err(mism("to"));
    }
    let data_hex = json_str(v, "data")?.trim_start_matches("0x");
    let data = hex_decode_local(data_hex).ok_or_else(|| mism("data"))?;
    let gross = u64::try_from(b.gross).map_err(|_| mism("gross"))?;
    match json_str(v, "method")? {
        "approve" => {
            if to != SEPOLIA_USDC_ERC20 {
                return Err(mism("to"));
            }
            let d = orbitra_rail_cctp::prepare::decode_erc20_approve_calldata(&data)
                .map_err(|_| mism("data"))?;
            if format!("0x{}", crate::auth::hex_lower(&d.spender)) != SEPOLIA_MESSENGER {
                return Err(mism("spender"));
            }
            if d.amount != gross {
                return Err(mism("amount"));
            }
        }
        "depositForBurnWithHook" => {
            if to != SEPOLIA_MESSENGER {
                return Err(mism("to"));
            }
            let d = orbitra_rail_cctp::prepare::decode_deposit_for_burn_with_hook_calldata(&data)
                .map_err(|_| mism("data"))?;
            if d.amount != gross {
                return Err(mism("amount"));
            }
            if i128::from(d.max_fee) > b.fee_cap {
                return Err(mism("maxFee"));
            }
            if format!("0x{}", crate::auth::hex_lower(&d.burn_token)) != SEPOLIA_USDC_ERC20 {
                return Err(mism("burnToken"));
            }
        }
        _ => return Err(mism("method")),
    }
    Ok(())
}

fn verify_soroban_envelope(
    unsigned_b64: &str,
    e: &PayloadExpectation<'_>,
) -> Result<(), GuardFailure> {
    use stellar_xdr::curr::{HostFunction, MuxedAccount, OperationBody, ScAddress, ScVal, Uint256};
    let env = TransactionEnvelope::from_xdr_base64(unsigned_b64, Limits::len(MAX_TX_XDR_BYTES))
        .map_err(|_| mism("xdr"))?;
    let TransactionEnvelope::Tx(v1) = env else {
        return Err(mism("envelope"));
    };
    let signer_pk = StrkeyPublicKey::from_string(e.signer)
        .map_err(|_| mism("signer"))?
        .0;
    if v1.tx.source_account != MuxedAccount::Ed25519(Uint256(signer_pk)) {
        return Err(mism("signer"));
    }
    let [op] = v1.tx.operations.as_slice() else {
        return Err(mism("operations"));
    };
    let OperationBody::InvokeHostFunction(ih) = &op.body else {
        return Err(mism("operation"));
    };
    let HostFunction::InvokeContract(call) = &ih.host_function else {
        return Err(mism("hostFunction"));
    };
    let want_contract = stellar_strkey::Contract::from_string(e.treasury_contract)
        .map_err(|_| mism("contract"))?
        .0;
    match &call.contract_address {
        ScAddress::Contract(id) if id.0 .0 == want_contract => {}
        _ => return Err(mism("contract")),
    }
    if call.function_name.0.as_slice() != e.soroban_method.as_bytes() {
        return Err(mism("method"));
    }
    let args: &[ScVal] = call.args.as_slice();
    let [who, intent] = args else {
        return Err(mism("args"));
    };
    let xdr = |v: &ScVal| v.to_xdr(Limits::len(MAX_TX_XDR_BYTES)).ok();
    let want_who = crate::rails::encode_sc_address(e.signer).ok_or_else(|| mism("signer"))?;
    if xdr(who).as_deref() != Some(want_who.as_slice()) {
        return Err(mism("operator"));
    }
    let want_intent =
        crate::rails::encode_bound_intent_scval(e.bound).ok_or_else(|| mism("intent"))?;
    if xdr(intent).as_deref() != Some(want_intent.as_slice()) {
        return Err(mism("intent"));
    }
    Ok(())
}

/// Decode the unsigned wallet payload and compare it to the approved intent. Unknown shapes fail closed.
pub fn verify_signing_payload(
    unsigned_b64: &str,
    e: &PayloadExpectation<'_>,
) -> Result<(), GuardFailure> {
    if let Some(raw) = crate::auth::base64_decode(unsigned_b64) {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&raw) {
            return verify_evm_envelope(&v, e);
        }
    }
    verify_soroban_envelope(unsigned_b64, e)
}

/// GOV-09: every authority fact the approval relied on must still hold at preparation.
/// `require_fresh_quote` is true at dispatch; reserve happens before the quote window matters.
pub fn require_authorization_fresh(
    s: &crate::treasury::BackendStore,
    agg: &crate::treasury::IntentAggregate,
    now: u64,
    require_fresh_quote: bool,
) -> Result<(), GuardFailure> {
    use orbitra_rail_common::{ApprovalState, PolicyState};
    let b = &agg.bound;
    let q = s
        .quotes
        .get(&agg.intent.quote_id)
        .ok_or(GuardFailure::Stale("quote"))?;
    if hex_prefixed(&b.quote_hash) != q.quote_hash {
        return Err(GuardFailure::Stale("quote"));
    }
    if require_fresh_quote {
        let exp = parse_rfc3339_utc_seconds(&q.quote.expires_at)
            .map_err(|_| GuardFailure::QuoteExpired)?;
        if now >= exp {
            return Err(GuardFailure::QuoteExpired);
        }
    }
    if q.quote.minimum.parse::<i128>().ok() != Some(b.minimum)
        || q.quote.fee.parse::<i128>().ok() != Some(b.fee_cap)
        || q.quote.native_cap.parse::<i128>().ok() != Some(b.native_cap)
    {
        return Err(GuardFailure::Stale("quote"));
    }
    if crate::treasury::route_code(&q.quote.route) != b.route {
        return Err(GuardFailure::Stale("route"));
    }
    if crate::treasury::action_code(&q.quote.action) != b.action {
        return Err(GuardFailure::Stale("action"));
    }
    let want_recipient =
        crate::treasury::parse_evm_bytes(&q.quote.beneficiary).unwrap_or_else(|| {
            let h = sha256(q.quote.beneficiary.as_bytes());
            let mut out = [0u8; 20];
            out.copy_from_slice(&h[..20]);
            out
        });
    if want_recipient != b.beneficiary {
        return Err(GuardFailure::Stale("recipient"));
    }
    let pol = s
        .policies
        .get(&agg.intent.policy_id)
        .ok_or(GuardFailure::Stale("policy"))?;
    if pol.policy.state != PolicyState::Active
        || pol.policy.version != b.version
        || pol.policy.digest != hex_prefixed(&b.policy_hash)
    {
        return Err(GuardFailure::Stale("policy"));
    }
    if !pol.policy.rules.routes.contains(&q.quote.route) {
        return Err(GuardFailure::Stale("route"));
    }
    if !pol
        .policy
        .rules
        .beneficiaries
        .contains(&q.quote.beneficiary)
    {
        return Err(GuardFailure::Stale("recipient"));
    }
    let t = s
        .treasuries
        .get(&agg.intent.treasury_id)
        .ok_or(GuardFailure::Stale("authority"))?;
    if t.treasury.contract != b.treasury
        || crate::treasury::parse_hex32(&t.treasury.epoch) != Some(b.epoch)
    {
        return Err(GuardFailure::Stale("authority"));
    }
    let valid = agg
        .approvals
        .values()
        .filter(|a| a.state == ApprovalState::Approved && a.digest == agg.intent.digest)
        .filter(|a| {
            let wallet = match s.users.get(&a.user_id) {
                Some(u) if u.enabled => Some(u.wallet.clone()),
                Some(_) => None,
                // Users are not always projected into the store; the approval preparation records the wallet.
                None => s.preparations.values().find_map(|p| match &p.action {
                    GovernanceAction::ApproveIntent {
                        intent_id,
                        approver_user_id,
                        approver_wallet,
                        approve: true,
                        ..
                    } if *intent_id == agg.intent.id && *approver_user_id == a.user_id => {
                        Some(approver_wallet.clone())
                    }
                    _ => None,
                }),
            };
            wallet.is_some_and(|w| pol.policy.rules.approvers.contains(&w) || t.admins.contains(&w))
        })
        .count();
    if (valid as u64) < u64::from(pol.policy.rules.threshold) {
        return Err(GuardFailure::Stale("authority"));
    }
    // Zero is the human case. On Stellar-source routes the contract then needs an admin or operator.
    if b.grant_id == [0u8; 32] {
        if q.quote.route != orbitra_rail_common::RouteId::CctpSepoliaStellarUsdcV1
            && !t.admins.contains(&b.proposer)
            && !t.operators.contains(&b.proposer)
        {
            return Err(GuardFailure::NilGrant);
        }
    } else {
        let grant_hex = hex_prefixed(&b.grant_id);
        let active = s.delegations.values().any(|d| {
            d.grant_id == grant_hex
                && d.delegation.treasury_id == agg.intent.treasury_id
                && d.delegation.user_id == agg.intent.proposer_id
                && !d.delegation.revoked
                && parse_rfc3339_utc_seconds(&d.delegation.expires_at).is_ok_and(|x| now < x)
        });
        if !active {
            return Err(GuardFailure::GrantInactive);
        }
    }
    Ok(())
}

fn hex_decode_local(h: &str) -> Option<Vec<u8>> {
    if !h.len().is_multiple_of(2) {
        return None;
    }
    (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(h.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{handle_challenge, handle_verify, sign_local_challenge, CSRF_HEADER};
    use crate::router_with_backend;
    use axum::body::to_bytes;
    use axum::http::header;
    use ed25519_dalek::{Signer, SigningKey};
    use orbitra_rail_common::{Role, Treasury, User};
    use stellar_xdr::curr::{
        Memo, MuxedAccount, Preconditions, SequenceNumber, Signature, TransactionExt,
        TransactionV1Envelope, Uint256,
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_api(app: axum::Router) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        format!("http://{addr}")
    }

    fn make_unsigned_tx_b64(signer_secret: &[u8; 32], seq: i64) -> (String, String) {
        let sk = SigningKey::from_bytes(signer_secret);
        let pk = sk.verifying_key().to_bytes();
        let g = StrkeyPublicKey(pk).to_string();
        let tx = Transaction {
            source_account: MuxedAccount::Ed25519(Uint256(pk)),
            fee: 100,
            seq_num: SequenceNumber(seq),
            cond: Preconditions::None,
            memo: Memo::None,
            operations: Vec::new().try_into().unwrap(),
            ext: TransactionExt::V0,
        };
        let env = TransactionEnvelope::Tx(TransactionV1Envelope {
            tx,
            signatures: Vec::new().try_into().unwrap(),
        });
        (g, env.to_xdr_base64(Limits::len(MAX_TX_XDR_BYTES)).unwrap())
    }

    fn sign_tx_b64(unsigned_b64: &str, secret: &[u8; 32]) -> String {
        let sk = SigningKey::from_bytes(secret);
        let pk = sk.verifying_key().to_bytes();
        let limits = Limits::len(MAX_TX_XDR_BYTES);
        let mut env = TransactionEnvelope::from_xdr_base64(unsigned_b64, limits.clone()).unwrap();
        if let TransactionEnvelope::Tx(ref mut v1) = env {
            let hash = tx_hash_bytes(&v1.tx, STELLAR_TESTNET_PASSPHRASE).unwrap();
            let sig = sk.sign(&hash);
            let mut hint = [0u8; 4];
            hint.copy_from_slice(&pk[28..32]);
            v1.signatures = vec![DecoratedSignature {
                hint: SignatureHint(hint),
                signature: Signature(sig.to_bytes().to_vec().try_into().unwrap()),
            }]
            .try_into()
            .unwrap();
        }
        env.to_xdr_base64(limits).unwrap()
    }

    async fn spawn_mock_rpc(body_json: &'static str, status_line: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 8192];
                let _ = sock.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body_json}",
                    body_json.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn verify_signed_envelope_accepts_valid_and_rejects_tamper_and_wrong_signer() {
        let signer_sk = [0x41u8; 32];
        let other_sk = [0x42u8; 32];
        let (signer_g, unsigned_b64) = make_unsigned_tx_b64(&signer_sk, 42);
        let signed_b64 = sign_tx_b64(&unsigned_b64, &signer_sk);

        assert!(verify_signed_soroban_envelope(
            &unsigned_b64,
            &signed_b64,
            &signer_g,
            STELLAR_TESTNET_PASSPHRASE
        )
        .is_ok());

        let wrong_sig = sign_tx_b64(&unsigned_b64, &other_sk);
        assert_eq!(
            verify_signed_soroban_envelope(
                &unsigned_b64,
                &wrong_sig,
                &signer_g,
                STELLAR_TESTNET_PASSPHRASE
            )
            .unwrap_err(),
            EnvelopeVerifyError::MissingOrInvalidSignature
        );

        let (_, tampered_unsigned) = make_unsigned_tx_b64(&signer_sk, 43);
        let tampered_signed = sign_tx_b64(&tampered_unsigned, &signer_sk);
        assert_eq!(
            verify_signed_soroban_envelope(
                &unsigned_b64,
                &tampered_signed,
                &signer_g,
                STELLAR_TESTNET_PASSPHRASE
            )
            .unwrap_err(),
            EnvelopeVerifyError::EnvelopeMismatch
        );
    }

    async fn login_local(auth: &AuthState, org_id: &str, wallet: &str) -> (String, String) {
        let mut h = HeaderMap::new();
        h.insert(header::ORIGIN, "http://localhost:3000".parse().unwrap());
        h.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
        let ch_resp = handle_challenge(
            auth,
            &h,
            format!(r#"{{"orgId":"{org_id}","wallet":"{wallet}","kind":"SEP10"}}"#).as_bytes(),
            "tr-ch",
        )
        .await
        .unwrap();
        let ch: orbitra_rail_common::Challenge =
            serde_json::from_slice(&to_bytes(ch_resp.into_body(), 16_384).await.unwrap()).unwrap();
        let sig = sign_local_challenge(wallet, &ch.payload);
        let vf_resp = handle_verify(
            auth,
            &h,
            format!(r#"{{"challengeId":"{}","signature":"{sig}"}}"#, ch.id).as_bytes(),
            "tr-vf",
        )
        .await
        .unwrap();
        let cookie = vf_resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let csrf = vf_resp
            .headers()
            .get(CSRF_HEADER)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        (cookie, csrf)
    }

    #[tokio::test]
    async fn broadcast_leases_once_handles_unknown_and_testnet_funding_fails_closed() {
        let org_id = "00000000-0000-4000-8000-000000000001";
        let tr_id = "00000000-0000-4000-8000-000000000010";
        let prep_id = "00000000-0000-4000-8000-000000000020";
        let prep_unk_id = "00000000-0000-4000-8000-000000000021";
        let now = 1_797_600_000u64;
        let signer_sk = [0x51u8; 32];
        let (signer_g, unsigned_b64) = make_unsigned_tx_b64(&signer_sk, 7);
        let signed_b64 = sign_tx_b64(&unsigned_b64, &signer_sk);

        let auth = AuthState::empty("http://localhost:3000");
        auth.set_fixed_now_secs(now);
        auth.seed_org(org_id, "Org");
        auth.seed_user(User {
            id: "00000000-0000-4000-8000-000000000002".to_owned(),
            org_id: org_id.to_owned(),
            wallet: signer_g.clone(),
            role: Role::Admin,
            enabled: true,
        });

        let rpc_ok = spawn_mock_rpc(
            r#"{"jsonrpc":"2.0","id":1,"result":{"status":"PENDING"}}"#,
            "200 OK",
        )
        .await;
        let mut backend = BackendState::empty();
        backend.config.rails.soroban_rpc_url = rpc_ok;
        backend.seed_org(org_id, "Org", &format_utc_rfc3339(now));
        backend.seed_treasury(
            Treasury {
                id: tr_id.to_owned(),
                org_id: org_id.to_owned(),
                name: "T".to_owned(),
                contract: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM".to_owned(),
                epoch: "0x1111111111111111111111111111111111111111111111111111111111111111"
                    .to_owned(),
                paused: false,
                created_at: format_utc_rfc3339(now),
            },
            vec![signer_g.clone()],
            vec![],
        );
        {
            let mut s = backend.store.write().unwrap();
            for pid in [prep_id, prep_unk_id] {
                s.preparations.insert(
                    pid.to_owned(),
                    PreparationRecord {
                        id: pid.to_owned(),
                        org_id: org_id.to_owned(),
                        subject_id: tr_id.to_owned(),
                        treasury_id: tr_id.to_owned(),
                        phase: Phase::Dispatch,
                        signer: signer_g.clone(),
                        network: NetworkId::StellarTestnet,
                        nonce: "0x01".to_owned(),
                        digest: "0x1111111111111111111111111111111111111111111111111111111111111111".to_owned(),
                        unsigned_b64: unsigned_b64.clone(),
                        expires_at: format_utc_rfc3339(now + 120),
                        expires_at_secs: now + 120,
                        tx_hash: None,
                        closed: false,
                        projection_state: "UNAPPLIED".to_owned(),
                        verified_observation_id: None,
                        quarantine_reason: None,
                        reserved_subject_id: None,
                        action: GovernanceAction::ApproveFunding {
                            treasury_id: tr_id.to_owned(),
                            contract: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM".to_owned(),
                            asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
                            amount: "10000000".to_owned(),
                            network: NetworkId::StellarTestnet,
                            funding_digest: "0x1111111111111111111111111111111111111111111111111111111111111111".to_owned(),
                            signer: signer_g.clone(),
                            until: now + 120,
                        },
                    },
                );
            }
        }
        let base = spawn_api(router_with_backend(auth.clone(), Some(backend.clone()))).await;
        let client = reqwest::Client::new();
        let (cookie, csrf) = login_local(&auth, org_id, &signer_g).await;

        let resp_ok = client
            .post(format!("{base}/api/v1/preparations/{prep_id}/broadcast"))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "22222222-2222-4222-8222-222222222201")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"signedTxXdr":"{signed_b64}","network":"stellar:testnet"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp_ok.status(), reqwest::StatusCode::ACCEPTED);
        let parsed: BroadcastResponse = resp_ok.json().await.unwrap();
        assert_eq!(parsed.status, "SUBMITTED");

        // Second broadcast with a new idempotency key is blocked by lease/closed (409)
        let resp_dup = client
            .post(format!("{base}/api/v1/preparations/{prep_id}/broadcast"))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "22222222-2222-4222-8222-222222222202")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"signedTxXdr":"{signed_b64}","network":"stellar:testnet"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp_dup.status(), reqwest::StatusCode::CONFLICT);

        // RPC 500 -> SUBMISSION_UNKNOWN (502), blocks resend (409)
        let rpc_bad = spawn_mock_rpc(r#"{"error":"down"}"#, "500 Internal Server Error").await;
        let mut backend_unk = backend;
        backend_unk.config.rails.soroban_rpc_url = rpc_bad;
        let base_unk = spawn_api(router_with_backend(auth.clone(), Some(backend_unk))).await;
        let resp_unk = client
            .post(format!(
                "{base_unk}/api/v1/preparations/{prep_unk_id}/broadcast"
            ))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "22222222-2222-4222-8222-222222222203")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"signedTxXdr":"{signed_b64}","network":"stellar:testnet"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp_unk.status(), reqwest::StatusCode::BAD_GATEWAY);
        let parsed_unk: BroadcastResponse = resp_unk.json().await.unwrap();
        assert_eq!(parsed_unk.status, "SUBMISSION_UNKNOWN");
        assert!(parsed_unk.next_step.unwrap().contains("Do not send again."));

        let resp_unk_retry = client
            .post(format!(
                "{base_unk}/api/v1/preparations/{prep_unk_id}/broadcast"
            ))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "22222222-2222-4222-8222-222222222204")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"signedTxXdr":"{signed_b64}","network":"stellar:testnet"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp_unk_retry.status(), reqwest::StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn testnet_blocks_synthetic_create_treasury_and_funding_prepare() {
        let org_id = "00000000-0000-4000-8000-000000000001";
        let tr_id = "00000000-0000-4000-8000-000000000010";
        let now = 1_797_600_000u64;
        let admin_sk = [0x61u8; 32];
        let op_sk = [0x62u8; 32];
        let (admin_g, _) = make_unsigned_tx_b64(&admin_sk, 1);
        let (op_g, _) = make_unsigned_tx_b64(&op_sk, 1);

        let mut auth = AuthState::empty("https://orbitra.79-137-204-191.nip.io");
        auth.mode = Mode::Testnet;
        auth.set_auth_signing_secret_for_test([0x71u8; 32]);
        auth.set_fixed_now_secs(now);
        auth.seed_org(org_id, "Org");
        auth.seed_user(User {
            id: "00000000-0000-4000-8000-000000000002".to_owned(),
            org_id: org_id.to_owned(),
            wallet: admin_g.clone(),
            role: Role::Admin,
            enabled: true,
        });
        let backend = BackendState::empty();
        backend.seed_org(org_id, "Org", &format_utc_rfc3339(now));
        backend.seed_treasury(
            Treasury {
                id: tr_id.to_owned(),
                org_id: org_id.to_owned(),
                name: "T".to_owned(),
                contract: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM".to_owned(),
                epoch: "0x1111111111111111111111111111111111111111111111111111111111111111"
                    .to_owned(),
                paused: false,
                created_at: format_utc_rfc3339(now),
            },
            vec![admin_g.clone()],
            vec![op_g.clone()],
        );
        let base = spawn_api(router_with_backend(auth.clone(), Some(backend))).await;
        let client = reqwest::Client::new();

        // Login with real SEP-10 signature
        let mut h = HeaderMap::new();
        h.insert(
            header::ORIGIN,
            "https://orbitra.79-137-204-191.nip.io".parse().unwrap(),
        );
        h.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
        let ch_resp = handle_challenge(
            &auth,
            &h,
            format!(r#"{{"orgId":"{org_id}","wallet":"{admin_g}","kind":"SEP10"}}"#).as_bytes(),
            "tr-ch",
        )
        .await
        .unwrap();
        let ch: orbitra_rail_common::Challenge =
            serde_json::from_slice(&to_bytes(ch_resp.into_body(), 16_384).await.unwrap()).unwrap();
        let limits = Limits::len(MAX_TX_XDR_BYTES);
        let mut env = TransactionEnvelope::from_xdr_base64(&ch.payload, limits.clone()).unwrap();
        if let TransactionEnvelope::Tx(ref mut v1) = env {
            let sk = SigningKey::from_bytes(&admin_sk);
            let pk = sk.verifying_key().to_bytes();
            let hash = tx_hash_bytes(&v1.tx, STELLAR_TESTNET_PASSPHRASE).unwrap();
            let sig = sk.sign(&hash);
            let mut hint = [0u8; 4];
            hint.copy_from_slice(&pk[28..32]);
            let mut sigs = v1.signatures.to_vec();
            sigs.push(DecoratedSignature {
                hint: SignatureHint(hint),
                signature: Signature(sig.to_bytes().to_vec().try_into().unwrap()),
            });
            v1.signatures = sigs.try_into().unwrap();
        }
        let signed = env.to_xdr_base64(limits).unwrap();
        let vf_resp = handle_verify(
            &auth,
            &h,
            format!(r#"{{"challengeId":"{}","signature":"{signed}"}}"#, ch.id).as_bytes(),
            "tr-vf",
        )
        .await
        .unwrap();
        let cookie = vf_resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let csrf = vf_resp
            .headers()
            .get(CSRF_HEADER)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();

        let resp_ct = client
            .post(format!("{base}/api/v1/treasuries"))
            .header("Origin", "https://orbitra.79-137-204-191.nip.io")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "33333333-3333-4333-8333-333333333301")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"name":"Real","admins":["{admin_g}"],"operators":["{op_g}"]}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp_ct.status(), reqwest::StatusCode::SERVICE_UNAVAILABLE);

        let resp_fund = client
            .post(format!("{base}/api/v1/treasuries/{tr_id}/funding/prepare"))
            .header("Origin", "https://orbitra.79-137-204-191.nip.io")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "33333333-3333-4333-8333-333333333302")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"network":"stellar:testnet","asset":"stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5","amount":"10000000","signer":"{admin_g}"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp_fund.status(), reqwest::StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn testnet_intents_fail_closed_and_block_synthetic_payloads() {
        let org_id = "00000000-0000-4000-8000-000000000011";
        let tr_id = "00000000-0000-4000-8000-000000000012";
        let pol_id = "00000000-0000-4000-8000-000000000013";
        let q_id = "00000000-0000-4000-8000-000000000014";
        let intent_id = "00000000-0000-4000-8000-000000000015";
        let user_id = "00000000-0000-4000-8000-000000000016";
        let acc_id = "00000000-0000-4000-8000-000000000017";
        let digest = "0x0606060606060606060606060606060606060606060606060606060606060606";
        let now = 1_797_600_000u64;
        let deadline = format_utc_rfc3339(now + 3600);
        let admin_sk = [0x81u8; 32];
        let op_sk = [0x82u8; 32];
        let (admin_g, _) = make_unsigned_tx_b64(&admin_sk, 1);
        let (op_g, _) = make_unsigned_tx_b64(&op_sk, 1);
        let contract = "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ";
        let usdc_xlm =
            "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
        let usdc_eth = "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";

        let mut auth = AuthState::empty("https://orbitra.79-137-204-191.nip.io");
        auth.mode = Mode::Testnet;
        auth.set_auth_signing_secret_for_test([0x91u8; 32]);
        auth.set_fixed_now_secs(now);
        auth.seed_org(org_id, "Org");
        auth.seed_user(User {
            id: user_id.to_owned(),
            org_id: org_id.to_owned(),
            wallet: admin_g.clone(),
            role: Role::Admin,
            enabled: true,
        });
        auth.seed_intent(org_id, tr_id, intent_id);

        let mut backend = BackendState::empty();
        // Unreachable: the default is the public testnet RPC, and `contract` is a real treasury there.
        backend.config.rails.soroban_rpc_url = "http://127.0.0.1:1".to_owned();
        backend.seed_org(org_id, "Org", &format_utc_rfc3339(now));
        backend.seed_treasury(
            Treasury {
                id: tr_id.to_owned(),
                org_id: org_id.to_owned(),
                name: "T".to_owned(),
                contract: contract.to_owned(),
                epoch: "0x1111111111111111111111111111111111111111111111111111111111111111"
                    .to_owned(),
                paused: false,
                created_at: format_utc_rfc3339(now),
            },
            vec![admin_g.clone()],
            vec![op_g.clone()],
        );
        backend.seed_user(User {
            id: user_id.to_owned(),
            org_id: org_id.to_owned(),
            wallet: admin_g.clone(),
            role: Role::Admin,
            enabled: true,
        });
        backend.seed_policy(orbitra_rail_common::PolicyVersion {
            id: pol_id.to_owned(),
            org_id: org_id.to_owned(),
            treasury_id: tr_id.to_owned(),
            version: 1,
            rules: orbitra_rail_common::Rules {
                start: format_utc_rfc3339(now - 60),
                end: format_utc_rfc3339(now + 7200),
                asset: usdc_xlm.to_owned(),
                routes: vec![orbitra_rail_common::RouteId::CctpStellarSepoliaUsdcV1],
                beneficiaries: vec!["0x1111111111111111111111111111111111111111".to_owned()],
                actions: vec![orbitra_rail_common::Action::Transfer],
                per_intent: "10000000".to_owned(),
                daily: "10000000".to_owned(),
                exposure: "10000000".to_owned(),
                fee_cap: "100000".to_owned(),
                native_cap: "1000000".to_owned(),
                minimum: "100".to_owned(),
                threshold: 1,
                approvers: vec![admin_g.clone()],
            },
            digest: "0x4444444444444444444444444444444444444444444444444444444444444444".to_owned(),
            state: orbitra_rail_common::PolicyState::Active,
        });
        {
            let mut s = backend.store.write().unwrap();
            let q_row_no = s.alloc_row_no();
            s.quotes.insert(
                q_id.to_owned(),
                crate::treasury::QuoteRow {
                    row_no: q_row_no,
                    quote: orbitra_rail_common::Quote {
                        capacity: None,
                        id: q_id.to_owned(),
                        org_id: org_id.to_owned(),
                        treasury_id: tr_id.to_owned(),
                        account_id: acc_id.to_owned(),
                        route: orbitra_rail_common::RouteId::CctpStellarSepoliaUsdcV1,
                        asset: usdc_xlm.to_owned(),
                        gross: "1000000".to_owned(),
                        beneficiary: "0x1111111111111111111111111111111111111111".to_owned(),
                        action: orbitra_rail_common::Action::Transfer,
                        destination_asset: usdc_eth.to_owned(),
                        fee: "10000".to_owned(),
                        fee_cap: "10000".to_owned(),
                        native_asset: "stellar:testnet/native/XLM".to_owned(),
                        native_cap: "100000".to_owned(),
                        minimum: "99000".to_owned(),
                        expires_at: deadline.clone(),
                        snapshot:
                            "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                                .to_owned(),
                    },
                    quote_hash:
                        "0x7777777777777777777777777777777777777777777777777777777777777777"
                            .to_owned(),
                    account_network: NetworkId::StellarTestnet,
                },
            );
            let contract_proposer = "GCEKZQERKKLQHZI7VWPNLVMYXTHBVQSQC5BXDCFOFJAAUSHRVYZ4TLLC";
            let i_row_no = s.alloc_row_no();
            s.intents.insert(
                intent_id.to_owned(),
                crate::treasury::IntentAggregate {
                    row_no: i_row_no,
                    intent: orbitra_rail_common::Intent {
                        id: intent_id.to_owned(),
                        org_id: org_id.to_owned(),
                        treasury_id: tr_id.to_owned(),
                        quote_id: q_id.to_owned(),
                        policy_id: pol_id.to_owned(),
                        proposer_id: user_id.to_owned(),
                        nonce: "0x8888888888888888888888888888888888888888888888888888888888888888"
                            .to_owned(),
                        digest: digest.to_owned(),
                        deadline: deadline.clone(),
                        status: orbitra_rail_common::Status::AwaitingApproval,
                        revision: 0,
                    },
                    bound: orbitra_rail_common::BoundIntent {
                        epoch: [0x11; 32],
                        org: [0x22; 16],
                        treasury: contract.to_owned(),
                        network_hash: [0x33; 32],
                        version: 1,
                        policy_hash: [0x44; 32],
                        // Not the approver: the contract (and API) refuse self-approval.
                        proposer: contract_proposer.to_owned(),
                        grant_id: [0; 32],
                        route: 1,
                        chain_id: 11_155_111,
                        source_asset: usdc_xlm.to_owned(),
                        destination_asset: usdc_eth.to_owned(),
                        gross: 1_000_000,
                        beneficiary: [0x11; 20],
                        action: 0,
                        handler: [0; 20],
                        minimum: 99_000,
                        fee_cap: 10_000,
                        native_cap: 100_000,
                        quote_hash: [0x77; 32],
                        nonce: [0x88; 32],
                        deadline: now + 3600,
                    },
                    assisted_funding: false,
                    transitions: Vec::new(),
                    approvals: std::collections::BTreeMap::new(),
                    reservation: None,
                    attempts: Vec::new(),
                    chain_txs: Vec::new(),
                    provider_message: None,
                    receipt: None,
                    dest_actions: Vec::new(),
                    recovery_claims: Vec::new(),
                    funded_at_secs: None,
                    action_failed: false,
                    last_action_attempt: 0,
                    proposer_auth: None,
                },
            );
        }
        let base = spawn_api(router_with_backend(auth.clone(), Some(backend.clone()))).await;
        let client = reqwest::Client::new();

        let mut h = HeaderMap::new();
        h.insert(
            header::ORIGIN,
            "https://orbitra.79-137-204-191.nip.io".parse().unwrap(),
        );
        h.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
        let ch_resp = handle_challenge(
            &auth,
            &h,
            format!(r#"{{"orgId":"{org_id}","wallet":"{admin_g}","kind":"SEP10"}}"#).as_bytes(),
            "ti-ch",
        )
        .await
        .unwrap();
        let ch: orbitra_rail_common::Challenge =
            serde_json::from_slice(&to_bytes(ch_resp.into_body(), 16_384).await.unwrap()).unwrap();
        let limits = Limits::len(MAX_TX_XDR_BYTES);
        let mut env = TransactionEnvelope::from_xdr_base64(&ch.payload, limits.clone()).unwrap();
        if let TransactionEnvelope::Tx(ref mut v1) = env {
            let sk = SigningKey::from_bytes(&admin_sk);
            let pk = sk.verifying_key().to_bytes();
            let hash = tx_hash_bytes(&v1.tx, STELLAR_TESTNET_PASSPHRASE).unwrap();
            let sig = sk.sign(&hash);
            let mut hint = [0u8; 4];
            hint.copy_from_slice(&pk[28..32]);
            let mut sigs = v1.signatures.to_vec();
            sigs.push(DecoratedSignature {
                hint: SignatureHint(hint),
                signature: Signature(sig.to_bytes().to_vec().try_into().unwrap()),
            });
            v1.signatures = sigs.try_into().unwrap();
        }
        let signed = env.to_xdr_base64(limits).unwrap();
        let vf_resp = handle_verify(
            &auth,
            &h,
            format!(r#"{{"challengeId":"{}","signature":"{signed}"}}"#, ch.id).as_bytes(),
            "ti-vf",
        )
        .await
        .unwrap();
        let cookie = vf_resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let csrf = vf_resp
            .headers()
            .get(CSRF_HEADER)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();

        // approve_intent with approve=true and approve=false both fail closed 503 without RPC.
        for (idx, flag) in ["true", "false"].iter().enumerate() {
            let r = client
                .post(format!("{base}/api/v1/intents/{intent_id}/approvals"))
                .header("Origin", "https://orbitra.79-137-204-191.nip.io")
                .header("Cookie", &cookie)
                .header(CSRF_HEADER, &csrf)
                .header(
                    "idempotency-key",
                    format!("44444444-4444-4444-8444-44444444440{idx}"),
                )
                .header("Content-Type", "application/json")
                .body(format!(r#"{{"digest":"{digest}","approve":{flag}}}"#))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), reqwest::StatusCode::SERVICE_UNAVAILABLE);
        }

        // prepare_intent fails closed 503 for VOID (from AwaitingApproval), RESERVE (from Authorized), MINT/DEPOSIT (from Pending).
        let void_r = client
            .post(format!("{base}/api/v1/intents/{intent_id}/prepare"))
            .header("Origin", "https://orbitra.79-137-204-191.nip.io")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "44444444-4444-4444-8444-444444444410")
            .header("Content-Type", "application/json")
            .body(format!(r#"{{"phase":"VOID","digest":"{digest}"}}"#))
            .send()
            .await
            .unwrap();
        assert_eq!(void_r.status(), reqwest::StatusCode::SERVICE_UNAVAILABLE);

        {
            let mut s = backend.store.write().unwrap();
            let agg = s.intents.get_mut(intent_id).unwrap();
            agg.intent.status = orbitra_rail_common::Status::Authorized;
            agg.bound.proposer = op_g.clone(); // only an operator proposer can reserve
            agg.approvals.insert(
                user_id.to_owned(),
                orbitra_rail_common::Approval {
                    id: "00000000-0000-4000-8000-000000000018".to_owned(),
                    org_id: org_id.to_owned(),
                    intent_id: intent_id.to_owned(),
                    user_id: user_id.to_owned(),
                    digest: digest.to_owned(),
                    expiry: deadline.clone(),
                    state: orbitra_rail_common::ApprovalState::Approved,
                },
            );
        }
        let res_r = client
            .post(format!("{base}/api/v1/intents/{intent_id}/prepare"))
            .header("Origin", "https://orbitra.79-137-204-191.nip.io")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "44444444-4444-4444-8444-444444444411")
            .header("Content-Type", "application/json")
            .body(format!(r#"{{"phase":"RESERVE","digest":"{digest}"}}"#))
            .send()
            .await
            .unwrap();
        assert_eq!(res_r.status(), reqwest::StatusCode::SERVICE_UNAVAILABLE);

        backend
            .store
            .write()
            .unwrap()
            .intents
            .get_mut(intent_id)
            .unwrap()
            .intent
            .status = orbitra_rail_common::Status::Pending;
        for (idx, phase) in ["MINT", "DEPOSIT"].iter().enumerate() {
            let r = client
                .post(format!("{base}/api/v1/intents/{intent_id}/prepare"))
                .header("Origin", "https://orbitra.79-137-204-191.nip.io")
                .header("Cookie", &cookie)
                .header(CSRF_HEADER, &csrf)
                .header(
                    "idempotency-key",
                    format!("44444444-4444-4444-8444-44444444442{idx}"),
                )
                .header("Content-Type", "application/json")
                .body(format!(r#"{{"phase":"{phase}","digest":"{digest}"}}"#))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), reqwest::StatusCode::SERVICE_UNAVAILABLE);
        }

        assert!(backend.store.read().unwrap().preparations.is_empty());

        // A held reservation is on chain: an off-chain cancel must not pretend to free it.
        {
            let mut s = backend.store.write().unwrap();
            let agg = s.intents.get_mut(intent_id).unwrap();
            agg.intent.status = orbitra_rail_common::Status::Reserved;
            agg.reservation = Some(orbitra_rail_common::Reservation {
                id: "00000000-0000-4000-8000-000000000019".to_owned(),
                org_id: org_id.to_owned(),
                intent_id: intent_id.to_owned(),
                gross: "10000000".to_owned(),
                asset: agg.bound.source_asset.clone(),
                expires_at: agg.intent.deadline.clone(),
                state: orbitra_rail_common::ReservationState::Held,
            });
        }
        let cancel_r = client
            .post(format!("{base}/api/v1/intents/{intent_id}/cancel"))
            .header("Origin", "https://orbitra.79-137-204-191.nip.io")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "44444444-4444-4444-8444-444444444430")
            .header("Content-Type", "application/json")
            .body(r#"{"reason":"test"}"#)
            .send()
            .await
            .unwrap();
        assert_eq!(cancel_r.status(), reqwest::StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn gov_01_funding_approval_never_pauses_treasury_and_closed_projects() {
        let org_id = "00000000-0000-4000-8000-000000000021";
        let tr_id = "00000000-0000-4000-8000-000000000022";
        let now = 1_797_600_000u64;
        let admin_sk = [0x55u8; 32];
        let (admin_g, _) = make_unsigned_tx_b64(&admin_sk, 1);

        let mut auth = AuthState::empty("http://localhost:3000");
        auth.mode = Mode::Local;
        auth.set_fixed_now_secs(now);
        auth.seed_org(org_id, "Org");
        auth.seed_user(User {
            id: "00000000-0000-4000-8000-000000000023".to_owned(),
            org_id: org_id.to_owned(),
            wallet: admin_g.clone(),
            role: Role::Admin,
            enabled: true,
        });
        let backend = BackendState::empty();
        backend.seed_org(org_id, "Org", &format_utc_rfc3339(now));
        backend.seed_treasury(
            Treasury {
                id: tr_id.to_owned(),
                org_id: org_id.to_owned(),
                name: "FundingT".to_owned(),
                contract: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ".to_owned(),
                epoch: "0x1111111111111111111111111111111111111111111111111111111111111111"
                    .to_owned(),
                paused: false,
                created_at: format_utc_rfc3339(now),
            },
            vec![admin_g.clone()],
            vec![],
        );
        let base = spawn_api(router_with_backend(auth.clone(), Some(backend.clone()))).await;
        let client = reqwest::Client::new();
        let (cookie, csrf) = login_local(&auth, org_id, &admin_g).await;

        let resp = client
            .post(format!("{base}/api/v1/treasuries/{tr_id}/funding/prepare"))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "55555555-5555-4555-8555-555555555501")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"network":"stellar:testnet","asset":"stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5","amount":"10000000","signer":"{admin_g}"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::OK);
        let prepared: Prepared = resp.json().await.unwrap();

        // Simulate RPC acceptance marking prep closed=true BEFORE finality observation (AUD-004).
        {
            let mut s = backend.store.write().unwrap();
            let p = s.preparations.get_mut(&prepared.id).unwrap();
            assert!(matches!(p.action, GovernanceAction::ApproveFunding { .. }));
            p.closed = true;
            p.tx_hash = Some(
                "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned(),
            );
        }

        // Observation MUST still run even though closed=true, and MUST NOT pause treasury or credit balance (AUD-003).
        backend
            .observe_preparation_finalized(&auth, &prepared.id, now + 10)
            .expect("observe ApproveFunding");
        let s = backend.store.read().unwrap();
        assert!(!s.treasuries.get(tr_id).unwrap().treasury.paused);
        assert!(s.ledger.is_empty());
        assert_eq!(
            s.preparations.get(&prepared.id).unwrap().projection_state,
            "APPLIED"
        );
        assert!(s.audit.iter().any(|a| a.event.kind == "funding.approved"));
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_r3_unknown_submission_lease_survives_restart() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set");
        let pg = crate::pg::PgStore::connect(&db_url)
            .await
            .expect("connect pg");
        pg.ensure_schema().await.expect("ensure schema");

        let org_id = "00000000-0000-4000-8000-000000000091";
        let user_id = "00000000-0000-4000-8000-000000000092";
        let tr_id = "00000000-0000-4000-8000-000000000093";
        let prep_id = "00000000-0000-4000-8000-000000000094";
        let now = 1_797_600_000u64;
        let signer_sk = [0x92u8; 32];
        let (signer_g, unsigned_b64) = make_unsigned_tx_b64(&signer_sk, 7);
        let signed_b64 = sign_tx_b64(&unsigned_b64, &signer_sk);

        let rpc_calls = Arc::new(AtomicUsize::new(0));
        let rpc_calls_srv = rpc_calls.clone();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let rpc_addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                if let Ok((mut sock, _)) = listener.accept().await {
                    rpc_calls_srv.fetch_add(1, Ordering::SeqCst);
                    let mut buf = [0u8; 8192];
                    let _ = sock.read(&mut buf).await;
                    let body =
                        r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"timeout"}}"#;
                    let resp = format!(
                        "HTTP/1.1 500 Internal Server Error\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            }
        });

        let mut auth = AuthState::empty("http://localhost:3000");
        auth.mode = Mode::Local;
        auth.set_fixed_now_secs(now);
        auth.seed_org(org_id, "TxOrg");
        let test_user = User {
            id: user_id.to_owned(),
            org_id: org_id.to_owned(),
            wallet: signer_g.clone(),
            role: Role::Admin,
            enabled: true,
        };
        auth.seed_user(test_user.clone());
        let mut backend = BackendState::empty();
        backend.pg = Some(pg.clone());
        backend.config.rails.soroban_rpc_url = format!("http://{rpc_addr}");
        backend.seed_org(org_id, "TxOrg", &format_utc_rfc3339(now));
        backend.seed_user(test_user);
        backend.seed_treasury(
            Treasury {
                id: tr_id.to_owned(),
                org_id: org_id.to_owned(),
                name: "TxT".to_owned(),
                contract: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ".to_owned(),
                epoch: format!("0x{}", "91".repeat(32)),
                paused: false,
                created_at: format_utc_rfc3339(now),
            },
            vec![signer_g.clone()],
            vec![],
        );
        {
            let mut s = backend.store.write().unwrap();
            s.preparations.insert(
                prep_id.to_owned(),
                PreparationRecord {
                    id: prep_id.to_owned(),
                    org_id: org_id.to_owned(),
                    subject_id: tr_id.to_owned(),
                    treasury_id: tr_id.to_owned(),
                    phase: Phase::Approve,
                    signer: signer_g.clone(),
                    network: NetworkId::StellarTestnet,
                    nonce: "0x2222222222222222222222222222222222222222222222222222222222222222".to_owned(),
                    digest: "0x3333333333333333333333333333333333333333333333333333333333333333".to_owned(),
                    unsigned_b64,
                    expires_at: format_utc_rfc3339(now + 120),
                    expires_at_secs: now + 120,
                    tx_hash: None,
                    closed: false,
                    projection_state: "UNAPPLIED".to_owned(),
                    verified_observation_id: None,
                    quarantine_reason: None,
                    reserved_subject_id: None,
                    action: GovernanceAction::ApproveFunding {
                        treasury_id: tr_id.to_owned(),
                        contract: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ".to_owned(),
                        asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
                        amount: "1000000".to_owned(),
                        network: NetworkId::StellarTestnet,
                        funding_digest: "0x3333333333333333333333333333333333333333333333333333333333333333".to_owned(),
                        signer: signer_g.clone(),
                        until: now + 120,
                    },
                },
            );
        }
        pg.sync_from_backend(&backend)
            .await
            .expect("initial seed sync");

        let base = spawn_api(router_with_backend(auth.clone(), Some(backend.clone()))).await;
        let client = reqwest::Client::new();
        let (cookie, csrf) = login_local(&auth, org_id, &signer_g).await;

        let resp_502 = client
            .post(format!("{base}/api/v1/preparations/{prep_id}/broadcast"))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "66666666-6666-4666-8666-666666666601")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"signedTxXdr":"{signed_b64}","network":"stellar:testnet"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp_502.status(), reqwest::StatusCode::BAD_GATEWAY);
        assert_eq!(rpc_calls.load(Ordering::SeqCst), 1);

        // Simulate full API restart using a fresh BackendState hydrated from PG17.
        let mut restarted = BackendState::empty();
        restarted.pg = Some(pg.clone());
        pg.hydrate_store(&restarted)
            .await
            .expect("hydrate after restart");
        assert!(matches!(
            restarted
                .store
                .read()
                .unwrap()
                .preparations
                .get(prep_id)
                .expect("hydrated prep")
                .action,
            GovernanceAction::ApproveFunding { .. }
        ));
        let detail = pg
            .get_preparation_pg(org_id, prep_id, now + 5)
            .await
            .expect("get_prep_pg")
            .expect("prep exists");
        assert_eq!(detail.status, "SUBMISSION_UNKNOWN");
        assert!(detail.tx_hash.is_some());

        // Resend with a NEW idempotency key MUST return 409 with zero second RPC call.
        let base2 = spawn_api(router_with_backend(auth.clone(), Some(restarted))).await;
        let resp_retry = client
            .post(format!("{base2}/api/v1/preparations/{prep_id}/broadcast"))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "66666666-6666-4666-8666-666666666602")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"signedTxXdr":"{signed_b64}","network":"stellar:testnet"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp_retry.status(), reqwest::StatusCode::CONFLICT);
        assert_eq!(rpc_calls.load(Ordering::SeqCst), 1);

        // Typed hydration MUST preserve ApproveFunding (never infer PauseTreasury).
        let prep_after = pg
            .get_preparation_pg(org_id, prep_id, now + 5)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(prep_after.status, "SUBMISSION_UNKNOWN");

        // Pre-0006 untyped row (action_payload IS NULL) MUST hydrate as LegacyQuarantined, NEVER PauseTreasury (AUD-004).
        let legacy_id = "00000000-0000-4000-8000-000000000095";
        {
            let mut tx = pg.pool().begin().await.unwrap();
            sqlx::query("SELECT set_config('orbitra.org', $1, true)")
                .bind(org_id)
                .execute(&mut *tx)
                .await
                .unwrap();
            sqlx::query(
                "INSERT INTO orb_preparation (id, org_id, subject_id, treasury_id, phase, signer, network, nonce, digest, unsigned_bytes, expires_at, closed) \
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $3::uuid, 'APPROVE', $4, 'stellar:testnet', '0x4444444444444444444444444444444444444444444444444444444444444444', $5, $6, now() + interval '1 hour', false) \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind(legacy_id)
            .bind(org_id)
            .bind(tr_id)
            .bind(&signer_g)
            .bind(&[0x44u8; 32][..])
            .bind(b"LEGACY".as_slice())
            .execute(&mut *tx)
            .await
            .unwrap();
            tx.commit().await.unwrap();
        }
        let quarantined = BackendState::empty();
        pg.hydrate_store(&quarantined)
            .await
            .expect("hydrate legacy quarantined");
        let q_prep = quarantined
            .store
            .read()
            .unwrap()
            .preparations
            .get(legacy_id)
            .expect("legacy prep hydrated")
            .clone();
        assert_eq!(q_prep.projection_state, "QUARANTINED");
        assert!(matches!(
            q_prep.action,
            GovernanceAction::LegacyQuarantined { .. }
        ));
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_tx04_concurrent_broadcast_single_winner() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = crate::pg::PgStore::connect(&db_url)
            .await
            .expect("connect pg");
        pg.ensure_schema().await.expect("ensure schema");

        let now = 1_797_600_100u64;
        let org_id = "00000000-0000-4000-8000-000000000401";
        let user_id = "00000000-0000-4000-8000-000000000402";
        let tr_id = "00000000-0000-4000-8000-000000000403";
        let prep_id = "00000000-0000-4000-8000-000000000404";

        let signer_sk = [0x51u8; 32];
        let (signer_g, unsigned_b64) = make_unsigned_tx_b64(&signer_sk, 9);
        let signed_b64 = sign_tx_b64(&unsigned_b64, &signer_sk);

        let rpc_calls = Arc::new(AtomicUsize::new(0));
        let rpc_calls_srv = rpc_calls.clone();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let rpc_addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                if let Ok((mut sock, _)) = listener.accept().await {
                    rpc_calls_srv.fetch_add(1, Ordering::SeqCst);
                    let mut buf = [0u8; 8192];
                    let _ = sock.read(&mut buf).await;
                    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
                    let body = r#"{"jsonrpc":"2.0","id":1,"result":{"status":"PENDING","hash":"deadbeef"}}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            }
        });

        let mut auth = AuthState::empty("http://localhost:3000");
        auth.mode = Mode::Local;
        auth.set_fixed_now_secs(now);
        auth.seed_org(org_id, "Tx04Org");
        let test_user = User {
            id: user_id.to_owned(),
            org_id: org_id.to_owned(),
            wallet: signer_g.clone(),
            role: Role::Admin,
            enabled: true,
        };
        auth.seed_user(test_user.clone());

        let mut backend1 = BackendState::empty();
        backend1.pg = Some(pg.clone());
        backend1.config.rails.soroban_rpc_url = format!("http://{rpc_addr}");
        backend1.seed_org(org_id, "Tx04Org", &format_utc_rfc3339(now));
        backend1.seed_user(test_user);
        backend1.seed_treasury(
            Treasury {
                id: tr_id.to_owned(),
                org_id: org_id.to_owned(),
                name: "Tx04T".to_owned(),
                contract: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ".to_owned(),
                epoch: format!("0x{}", "41".repeat(32)),
                paused: false,
                created_at: format_utc_rfc3339(now),
            },
            vec![signer_g.clone()],
            vec![],
        );
        {
            let mut s = backend1.store.write().unwrap();
            s.preparations.insert(
                prep_id.to_owned(),
                PreparationRecord {
                    id: prep_id.to_owned(),
                    org_id: org_id.to_owned(),
                    subject_id: tr_id.to_owned(),
                    treasury_id: tr_id.to_owned(),
                    phase: Phase::Approve,
                    signer: signer_g.clone(),
                    network: NetworkId::StellarTestnet,
                    nonce: format!("0x{}", "41".repeat(32)),
                    digest: format!("0x{}", "42".repeat(32)),
                    unsigned_b64,
                    expires_at: format_utc_rfc3339(now + 120),
                    expires_at_secs: now + 120,
                    tx_hash: None,
                    closed: false,
                    projection_state: "UNAPPLIED".to_owned(),
                    verified_observation_id: None,
                    quarantine_reason: None,
                    reserved_subject_id: None,
                    action: GovernanceAction::ApproveFunding {
                        treasury_id: tr_id.to_owned(),
                        contract: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ".to_owned(),
                        asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
                        amount: "1000000".to_owned(),
                        network: NetworkId::StellarTestnet,
                        funding_digest: format!("0x{}", "42".repeat(32)),
                        signer: signer_g.clone(),
                        until: now + 120,
                    },
                },
            );
        }
        pg.sync_from_backend(&backend1).await.expect("seed tx04");

        // Second independent BackendState simulating a separate API replica sharing PG.
        let mut backend2 = BackendState::empty();
        backend2.pg = Some(pg.clone());
        backend2.config.rails.soroban_rpc_url = format!("http://{rpc_addr}");
        pg.hydrate_store(&backend2).await.expect("hydrate backend2");

        let base1 = spawn_api(router_with_backend(auth.clone(), Some(backend1))).await;
        let base2 = spawn_api(router_with_backend(auth.clone(), Some(backend2))).await;
        let client = reqwest::Client::new();
        let (cookie, csrf) = login_local(&auth, org_id, &signer_g).await;
        let payload = format!(r#"{{"signedTxXdr":"{signed_b64}","network":"stellar:testnet"}}"#);

        let f1 = client
            .post(format!("{base1}/api/v1/preparations/{prep_id}/broadcast"))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "77777777-7777-4777-8777-777777777701")
            .header("Content-Type", "application/json")
            .body(payload.clone())
            .send();
        let f2 = client
            .post(format!("{base2}/api/v1/preparations/{prep_id}/broadcast"))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "77777777-7777-4777-8777-777777777702")
            .header("Content-Type", "application/json")
            .body(payload)
            .send();
        let (r1, r2) = tokio::join!(f1, f2);
        let s1 = r1.unwrap().status();
        let s2 = r2.unwrap().status();
        let statuses = [s1, s2];
        assert!(
            statuses.contains(&reqwest::StatusCode::ACCEPTED),
            "expected one 202 winner, got {statuses:?}"
        );
        assert!(
            statuses.contains(&reqwest::StatusCode::CONFLICT),
            "expected one 409 loser, got {statuses:?}"
        );
        assert_eq!(rpc_calls.load(Ordering::SeqCst), 1);

        let mut tx = pg.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *tx)
            .await
            .unwrap();
        let lease_cnt: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM orb_broadcast_lease WHERE org_id = $1::uuid AND preparation_id = $2::uuid",
        )
        .bind(org_id)
        .bind(prep_id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        assert_eq!(lease_cnt, 1);
        tx.commit().await.unwrap();
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_tx05_crash_stages_preserve_lease() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = crate::pg::PgStore::connect(&db_url)
            .await
            .expect("connect pg");
        pg.ensure_schema().await.expect("ensure schema");

        let now = 1_797_600_200u64;
        let org_id = "00000000-0000-4000-8000-000000000501";
        let user_id = "00000000-0000-4000-8000-000000000502";
        let tr_id = "00000000-0000-4000-8000-000000000503";
        let prep_id = "00000000-0000-4000-8000-000000000504";

        let signer_sk = [0x61u8; 32];
        let (signer_g, unsigned_b64) = make_unsigned_tx_b64(&signer_sk, 11);
        let signed_b64 = sign_tx_b64(&unsigned_b64, &signer_sk);

        let rpc_calls = Arc::new(AtomicUsize::new(0));
        let rpc_calls_srv = rpc_calls.clone();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let rpc_addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                if let Ok((mut sock, _)) = listener.accept().await {
                    rpc_calls_srv.fetch_add(1, Ordering::SeqCst);
                    let mut buf = [0u8; 8192];
                    let _ = sock.read(&mut buf).await;
                    let body = r#"{"jsonrpc":"2.0","id":1,"result":{"status":"PENDING","hash":"deadbeef"}}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            }
        });

        let mut auth = AuthState::empty("http://localhost:3000");
        auth.mode = Mode::Local;
        auth.set_fixed_now_secs(now);
        auth.seed_org(org_id, "Tx05Org");
        let test_user = User {
            id: user_id.to_owned(),
            org_id: org_id.to_owned(),
            wallet: signer_g.clone(),
            role: Role::Admin,
            enabled: true,
        };
        auth.seed_user(test_user.clone());
        let mut backend = BackendState::empty();
        backend.pg = Some(pg.clone());
        backend.config.rails.soroban_rpc_url = format!("http://{rpc_addr}");
        backend.seed_org(org_id, "Tx05Org", &format_utc_rfc3339(now));
        backend.seed_user(test_user);
        backend.seed_treasury(
            Treasury {
                id: tr_id.to_owned(),
                org_id: org_id.to_owned(),
                name: "Tx05T".to_owned(),
                contract: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ".to_owned(),
                epoch: format!("0x{}", "59".repeat(32)),
                paused: false,
                created_at: format_utc_rfc3339(now),
            },
            vec![signer_g.clone()],
            vec![],
        );
        {
            let mut s = backend.store.write().unwrap();
            s.preparations.insert(
                prep_id.to_owned(),
                PreparationRecord {
                    id: prep_id.to_owned(),
                    org_id: org_id.to_owned(),
                    subject_id: tr_id.to_owned(),
                    treasury_id: tr_id.to_owned(),
                    phase: Phase::Approve,
                    signer: signer_g.clone(),
                    network: NetworkId::StellarTestnet,
                    nonce: format!("0x{}", "51".repeat(32)),
                    digest: format!("0x{}", "52".repeat(32)),
                    unsigned_b64,
                    expires_at: format_utc_rfc3339(now + 120),
                    expires_at_secs: now + 120,
                    tx_hash: None,
                    closed: false,
                    projection_state: "UNAPPLIED".to_owned(),
                    verified_observation_id: None,
                    quarantine_reason: None,
                    reserved_subject_id: None,
                    action: GovernanceAction::ApproveFunding {
                        treasury_id: tr_id.to_owned(),
                        contract: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ".to_owned(),
                        asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
                        amount: "1000000".to_owned(),
                        network: NetworkId::StellarTestnet,
                        funding_digest: format!("0x{}", "52".repeat(32)),
                        signer: signer_g.clone(),
                        until: now + 120,
                    },
                },
            );
        }
        pg.sync_from_backend(&backend).await.expect("seed tx05");

        // Crash stage (a): lease committed before RPC send, process crashes before calling RPC.
        let mut tx = pg.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(org_id)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO orb_broadcast_lease \
             (id, org_id, preparation_id, signer_user_id, network, tx_hash, signed_xdr_sha256, state, leased_at, lease_expires_at, updated_at) \
             VALUES ('00000000-0000-4000-8000-000000000505'::uuid, $1::uuid, $2::uuid, $3::uuid, 'stellar:testnet', $4, $5, 'LEASED', now() - interval '2 hour', now() - interval '1 hour', now() - interval '2 hour')",
        )
        .bind(org_id)
        .bind(prep_id)
        .bind(user_id)
        .bind(format!("0x{}", "59".repeat(32)))
        .bind(format!("0x{}", "5a".repeat(32)))
        .execute(&mut *tx)
        .await
        .expect("insert crashed lease");
        tx.commit().await.unwrap();
        drop(backend);

        // Fresh restarted process: even though lease_expires_at is in the past, resend MUST return 409 with 0 RPC calls.
        let mut restarted = BackendState::empty();
        restarted.pg = Some(pg.clone());
        restarted.config.rails.soroban_rpc_url = format!("http://{rpc_addr}");
        pg.hydrate_store(&restarted)
            .await
            .expect("hydrate restarted");

        let base = spawn_api(router_with_backend(auth.clone(), Some(restarted))).await;
        let client = reqwest::Client::new();
        let (cookie, csrf) = login_local(&auth, org_id, &signer_g).await;
        let resp = client
            .post(format!("{base}/api/v1/preparations/{prep_id}/broadcast"))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "88888888-8888-4888-8888-888888888801")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"signedTxXdr":"{signed_b64}","network":"stellar:testnet"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::CONFLICT);
        assert_eq!(rpc_calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn broadcast_rejects_tampered_xdr_and_expired_prep_with_zero_rpc_calls() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let now = 1_797_600_400u64;
        let org_id = "00000000-0000-4000-8000-000000000601";
        let user_id = "00000000-0000-4000-8000-000000000602";
        let tr_id = "00000000-0000-4000-8000-000000000603";
        let prep_ok_id = "00000000-0000-4000-8000-000000000604";
        let prep_exp_id = "00000000-0000-4000-8000-000000000605";

        let signer_sk = [0x71u8; 32];
        let (signer_g, unsigned_b64) = make_unsigned_tx_b64(&signer_sk, 21);
        let (_, tampered_unsigned_b64) = make_unsigned_tx_b64(&signer_sk, 999);
        let signed_tampered = sign_tx_b64(&tampered_unsigned_b64, &signer_sk);
        let signed_for_expired = sign_tx_b64(&unsigned_b64, &signer_sk);

        let rpc_calls = Arc::new(AtomicUsize::new(0));
        let rpc_calls_srv = rpc_calls.clone();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let rpc_addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                if let Ok((mut sock, _)) = listener.accept().await {
                    rpc_calls_srv.fetch_add(1, Ordering::SeqCst);
                    let mut buf = [0u8; 4096];
                    let _ = sock.read(&mut buf).await;
                    let _ = sock
                        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                        .await;
                }
            }
        });

        let mut auth = AuthState::empty("http://localhost:3000");
        auth.mode = Mode::Local;
        auth.set_fixed_now_secs(now);
        auth.seed_org(org_id, "F4EdgeOrg");
        let test_user = User {
            id: user_id.to_owned(),
            org_id: org_id.to_owned(),
            wallet: signer_g.clone(),
            role: Role::Admin,
            enabled: true,
        };
        auth.seed_user(test_user.clone());
        let mut backend = BackendState::empty();
        backend.config.rails.soroban_rpc_url = format!("http://{rpc_addr}");
        backend.seed_org(org_id, "F4EdgeOrg", &format_utc_rfc3339(now));
        backend.seed_user(test_user);
        backend.seed_treasury(
            Treasury {
                id: tr_id.to_owned(),
                org_id: org_id.to_owned(),
                name: "F4T".to_owned(),
                contract: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ".to_owned(),
                epoch: format!("0x{}", "11".repeat(32)),
                paused: false,
                created_at: format_utc_rfc3339(now),
            },
            vec![signer_g.clone()],
            vec![],
        );
        {
            let mut s = backend.store.write().unwrap();
            for (pid, exp) in [(prep_ok_id, now + 120), (prep_exp_id, now - 1)] {
                s.preparations.insert(
                    pid.to_owned(),
                    PreparationRecord {
                        id: pid.to_owned(),
                        org_id: org_id.to_owned(),
                        subject_id: tr_id.to_owned(),
                        treasury_id: tr_id.to_owned(),
                        phase: Phase::Approve,
                        signer: signer_g.clone(),
                        network: NetworkId::StellarTestnet,
                        nonce: format!("0x{}{}", pid.chars().last().unwrap(), "1".repeat(63)),
                        digest: format!("0x{}", "62".repeat(32)),
                        unsigned_b64: unsigned_b64.clone(),
                        expires_at: format_utc_rfc3339(exp),
                        expires_at_secs: exp,
                        tx_hash: None,
                        closed: false,
                        projection_state: "UNAPPLIED".to_owned(),
                        verified_observation_id: None,
                        quarantine_reason: None,
                        reserved_subject_id: None,
                        action: GovernanceAction::ApproveFunding {
                            treasury_id: tr_id.to_owned(),
                            contract: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ".to_owned(),
                            asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
                            amount: "1000000".to_owned(),
                            network: NetworkId::StellarTestnet,
                            funding_digest: format!("0x{}", "62".repeat(32)),
                            signer: signer_g.clone(),
                            until: exp,
                        },
                    },
                );
            }
        }

        let base = spawn_api(router_with_backend(auth.clone(), Some(backend))).await;
        let client = reqwest::Client::new();
        let (cookie, csrf) = login_local(&auth, org_id, &signer_g).await;

        let bad_sig = client
            .post(format!("{base}/api/v1/preparations/{prep_ok_id}/broadcast"))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "99999999-9999-4999-8999-999999999901")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"signedTxXdr":"{signed_tampered}","network":"stellar:testnet"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_sig.status(), reqwest::StatusCode::UNPROCESSABLE_ENTITY);

        let expired = client
            .post(format!(
                "{base}/api/v1/preparations/{prep_exp_id}/broadcast"
            ))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "99999999-9999-4999-8999-999999999902")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"signedTxXdr":"{signed_for_expired}","network":"stellar:testnet"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(expired.status(), reqwest::StatusCode::CONFLICT);
        assert_eq!(rpc_calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL (live PostgreSQL)"]
    async fn live_pg_outcome_persist_failure_returns_502_submission_unknown_and_locks_lease() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = crate::pg::PgStore::connect(&db_url)
            .await
            .expect("connect pg");
        pg.ensure_schema().await.expect("ensure schema");

        let now = 1_797_600_500u64;
        let org_id = "00000000-0000-4000-8000-000000000701";
        let user_id = "00000000-0000-4000-8000-000000000702";
        let tr_id = "00000000-0000-4000-8000-000000000703";
        let prep_id = "00000000-0000-4000-8000-000000000704";

        let signer_sk = [0x81u8; 32];
        let (signer_g, unsigned_b64) = make_unsigned_tx_b64(&signer_sk, 31);
        let signed_b64 = sign_tx_b64(&unsigned_b64, &signer_sk);

        let pg_for_rpc = pg.clone();
        let rpc_calls = Arc::new(AtomicUsize::new(0));
        let rpc_calls_srv = rpc_calls.clone();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let rpc_addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                if let Ok((mut sock, _)) = listener.accept().await {
                    rpc_calls_srv.fetch_add(1, Ordering::SeqCst);
                    let mut buf = [0u8; 8192];
                    let _ = sock.read(&mut buf).await;
                    // Simulate PG loss right after lease commit and Soroban RPC accept.
                    pg_for_rpc.pool().close().await;
                    let body = r#"{"jsonrpc":"2.0","id":1,"result":{"status":"PENDING","hash":"feedbeef"}}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            }
        });

        let mut auth = AuthState::empty("http://localhost:3000");
        auth.mode = Mode::Local;
        auth.set_fixed_now_secs(now);
        auth.seed_org(org_id, "TxFailOrg");
        let test_user = User {
            id: user_id.to_owned(),
            org_id: org_id.to_owned(),
            wallet: signer_g.clone(),
            role: Role::Admin,
            enabled: true,
        };
        auth.seed_user(test_user.clone());
        let mut backend = BackendState::empty();
        backend.pg = Some(pg.clone());
        backend.config.rails.soroban_rpc_url = format!("http://{rpc_addr}");
        backend.seed_org(org_id, "TxFailOrg", &format_utc_rfc3339(now));
        backend.seed_user(test_user);
        backend.seed_treasury(
            Treasury {
                id: tr_id.to_owned(),
                org_id: org_id.to_owned(),
                name: "TxFailT".to_owned(),
                contract: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ".to_owned(),
                epoch: format!("0x{}", "71".repeat(32)),
                paused: false,
                created_at: format_utc_rfc3339(now),
            },
            vec![signer_g.clone()],
            vec![],
        );
        {
            let mut s = backend.store.write().unwrap();
            s.preparations.insert(
                prep_id.to_owned(),
                PreparationRecord {
                    id: prep_id.to_owned(),
                    org_id: org_id.to_owned(),
                    subject_id: tr_id.to_owned(),
                    treasury_id: tr_id.to_owned(),
                    phase: Phase::Approve,
                    signer: signer_g.clone(),
                    network: NetworkId::StellarTestnet,
                    nonce: format!("0x{}", "71".repeat(32)),
                    digest: format!("0x{}", "72".repeat(32)),
                    unsigned_b64,
                    expires_at: format_utc_rfc3339(now + 120),
                    expires_at_secs: now + 120,
                    tx_hash: None,
                    closed: false,
                    projection_state: "UNAPPLIED".to_owned(),
                    verified_observation_id: None,
                    quarantine_reason: None,
                    reserved_subject_id: None,
                    action: GovernanceAction::ApproveFunding {
                        treasury_id: tr_id.to_owned(),
                        contract: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ".to_owned(),
                        asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
                        amount: "1000000".to_owned(),
                        network: NetworkId::StellarTestnet,
                        funding_digest: format!("0x{}", "72".repeat(32)),
                        signer: signer_g.clone(),
                        until: now + 120,
                    },
                },
            );
        }
        pg.sync_from_backend(&backend)
            .await
            .expect("seed fail pg test");

        let base = spawn_api(router_with_backend(auth.clone(), Some(backend))).await;
        let client = reqwest::Client::new();
        let (cookie, csrf) = login_local(&auth, org_id, &signer_g).await;
        let resp = client
            .post(format!("{base}/api/v1/preparations/{prep_id}/broadcast"))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "77777777-7777-4777-8777-777777777701")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"signedTxXdr":"{signed_b64}","network":"stellar:testnet"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::BAD_GATEWAY);
        let parsed: BroadcastResponse = resp.json().await.unwrap();
        assert_eq!(parsed.status, "SUBMISSION_UNKNOWN");
        assert_eq!(rpc_calls.load(Ordering::SeqCst), 1);

        // Fresh PG pool reconnect: durable lease remains locked in PG, so resend MUST return 409 with 0 extra RPC calls.
        let pg2 = crate::pg::PgStore::connect(&db_url)
            .await
            .expect("reconnect pg2");
        let mut restarted = BackendState::empty();
        restarted.pg = Some(pg2.clone());
        restarted.config.rails.soroban_rpc_url = format!("http://{rpc_addr}");
        pg2.hydrate_store(&restarted)
            .await
            .expect("hydrate after pg reconnect");
        let base2 = spawn_api(router_with_backend(auth.clone(), Some(restarted))).await;
        let resend = client
            .post(format!("{base2}/api/v1/preparations/{prep_id}/broadcast"))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "77777777-7777-4777-8777-777777777702")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"signedTxXdr":"{signed_b64}","network":"stellar:testnet"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resend.status(), reqwest::StatusCode::CONFLICT);
        assert_eq!(rpc_calls.load(Ordering::SeqCst), 1);
    }
}
