use std::collections::BTreeMap;
use std::sync::{OnceLock, RwLock};

use axum::{
    extract::Request,
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use ed25519_dalek::SigningKey;
use orbitra_rail_common::{Challenge, Identity, Mode, Organization, ProofKind, Role, User};
use serde::Deserialize;

use crate::auth::{
    apply_private_headers, base64_decode, base64_encode, base64url_encode, ct_eq,
    format_utc_rfc3339, hex_lower, hex_prefixed, is_valid_stellar_strkey, is_valid_uuid_v4,
    parse_json_body, sha256, verify_origin, ApiError, AuthState, ChallengeRecord, SessionRecord,
    BOOTSTRAP_ORG_ID, CHALLENGE_TTL_SECS, CSRF_HEADER, SESSION_ABS_TTL_SECS, SESSION_COOKIE_NAME,
    SESSION_IDLE_TTL_SECS,
};
use crate::identity_r3;
use crate::treasury::{parse_rfc3339_utc_seconds, state_conflict, BackendState};

fn default_sep10() -> ProofKind {
    ProofKind::Sep10
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RegisterChallengeRequest {
    pub wallet: String,
    pub org_name: String,
    #[serde(default = "default_sep10")]
    pub kind: ProofKind,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RegisterVerifyRequest {
    pub challenge_id: String,
    pub signature: String,
    pub org_name: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InviteChallengeRequest {
    pub org_id: String,
    pub wallet: String,
    pub invite_token: String,
    #[serde(default = "default_sep10")]
    pub kind: ProofKind,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InviteAcceptRequest {
    pub challenge_id: String,
    pub signature: String,
}

const MAX_PENDING_INVITE_BINDINGS: usize = 4096;

#[derive(Clone, Debug)]
struct PendingInviteBinding {
    invitation_id: String,
    org_id: String,
    wallet: String,
    role: Role,
    expires_at: u64,
}

fn pending_invite_bindings() -> &'static RwLock<BTreeMap<String, PendingInviteBinding>> {
    static MAP: OnceLock<RwLock<BTreeMap<String, PendingInviteBinding>>> = OnceLock::new();
    MAP.get_or_init(|| RwLock::new(BTreeMap::new()))
}

fn validate_org_name(raw: &str, trace_id: &str) -> Result<String, ApiError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 256 || trimmed == "__orbitra_bootstrap__" {
        return Err(ApiError::invalid_request(trace_id));
    }
    Ok(trimmed.to_owned())
}

fn build_sep10_or_local_challenge(
    auth: &AuthState,
    org_id: &str,
    wallet: &str,
    purpose: identity_r3::ChallengePurpose,
    trace_id: &str,
) -> Result<ChallengeRecord, ApiError> {
    let now = auth.now_secs();
    let expires_at = now.saturating_add(CHALLENGE_TTL_SECS);
    let challenge_id = auth.new_uuid();
    let nonce_bytes = auth.random_32();
    let nonce = hex_lower(&nonce_bytes);
    let domain = auth.origin_domain().to_owned();

    let (payload_b64, digest, server_pubkey, rec_expires_at) = if auth.mode == Mode::Testnet {
        let server_secret = auth
            .auth_signing_secret()
            .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
        let sep10 = identity_r3::build_sep10_challenge(&identity_r3::Sep10ChallengeParams {
            server_secret: &server_secret,
            client_account: wallet,
            domain: &domain,
            home_domain: &domain,
            purpose,
            nonce: &nonce_bytes,
            issued_at: now,
            expires_at,
            network_passphrase: identity_r3::STELLAR_TESTNET_PASSPHRASE,
        })
        .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
        (
            sep10.unsigned_xdr_b64,
            sep10.tx_hash,
            Some(sep10.server_pubkey),
            sep10.expires_at,
        )
    } else {
        let issued_str = format_utc_rfc3339(now);
        let exp_str = format_utc_rfc3339(expires_at);
        let raw_payload = format!(
            "{{\"domain\":\"{}\",\"orgId\":\"{}\",\"wallet\":\"{}\",\"kind\":\"SEP10\",\"purpose\":\"{}\",\"nonce\":\"{}\",\"issuedAt\":\"{}\",\"expiresAt\":\"{}\"}}",
            auth.allowed_origin,
            org_id,
            wallet,
            purpose.as_str(),
            nonce,
            issued_str,
            exp_str
        );
        let b64 = base64_encode(raw_payload.as_bytes());
        let d = sha256(b64.as_bytes());
        (b64, d, None, expires_at)
    };

    Ok(ChallengeRecord {
        id: challenge_id,
        org_id: org_id.to_owned(),
        wallet: wallet.to_owned(),
        kind: ProofKind::Sep10,
        payload_b64,
        digest,
        expires_at: rec_expires_at,
        used: false,
        expected_domain: domain,
        expected_uri: auth.allowed_origin.clone(),
        nonce,
        purpose,
        server_pubkey,
        treasury_id: None,
    })
}

fn verify_challenge_signature(
    auth: &AuthState,
    ch: &ChallengeRecord,
    expected_purpose: identity_r3::ChallengePurpose,
    signature: &str,
    now: u64,
    trace_id: &str,
) -> Result<(), ApiError> {
    if signature.is_empty() || signature.len() > 65_536 {
        return Err(ApiError::invalid_request(trace_id));
    }
    let Some(sig_bytes) = base64_decode(signature) else {
        return Err(ApiError::invalid_proof(trace_id));
    };
    if sig_bytes.is_empty() {
        return Err(ApiError::invalid_proof(trace_id));
    }
    if ch.used || now > ch.expires_at {
        return Err(ApiError::session_required(trace_id));
    }
    if ch.purpose != expected_purpose {
        return Err(ApiError::invalid_proof(trace_id));
    }
    if auth.mode == Mode::Local {
        let expected_sig =
            sha256(format!("ORBITRA-LOCAL-PROOF-V1:{}:{}", ch.wallet, ch.payload_b64).as_bytes());
        if !ct_eq(&sig_bytes, &expected_sig) {
            return Err(ApiError::invalid_proof(trace_id));
        }
        return Ok(());
    }
    let secret = auth
        .auth_signing_secret()
        .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
    let active_server_pk = SigningKey::from_bytes(&secret).verifying_key().to_bytes();
    let Some(ref server_pk) = ch.server_pubkey else {
        return Err(ApiError::invalid_proof(trace_id));
    };
    if !ct_eq(server_pk, &active_server_pk) {
        return Err(ApiError::invalid_proof(trace_id));
    }
    let verified = identity_r3::verify_sep10_response(&identity_r3::Sep10VerifyParams {
        signed_xdr_b64: signature,
        expected_challenge_xdr_b64: &ch.payload_b64,
        expected_server_pubkey: server_pk,
        expected_client_account: &ch.wallet,
        expected_domain: &ch.expected_domain,
        expected_home_domain: &ch.expected_domain,
        expected_purpose,
        network_passphrase: identity_r3::STELLAR_TESTNET_PASSPHRASE,
        now_secs: now,
    })
    .map_err(|err| match err {
        identity_r3::IdentityError::Expired => ApiError::session_required(trace_id),
        _ => ApiError::invalid_proof(trace_id),
    })?;
    if !ct_eq(&verified.tx_hash, &ch.digest) || verified.client_account != ch.wallet {
        return Err(ApiError::invalid_proof(trace_id));
    }
    Ok(())
}

async fn issue_session_response(
    auth: &AuthState,
    backend: &BackendState,
    user: User,
    status: StatusCode,
    now: u64,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session_token = base64url_encode(&auth.random_32());
    let token_hash = sha256(session_token.as_bytes());
    let csrf_token = hex_prefixed(&auth.random_32());
    let session_id = auth.new_uuid();
    let idle_expires_at = now.saturating_add(SESSION_IDLE_TTL_SECS);
    let abs_expires_at = now.saturating_add(SESSION_ABS_TTL_SECS);
    let expires_at = idle_expires_at.min(abs_expires_at);
    let rec = SessionRecord {
        id: session_id,
        org_id: user.org_id.clone(),
        user_id: user.id.clone(),
        csrf_token: csrf_token.clone(),
        created_at: now,
        last_seen_at: now,
        idle_expires_at,
        abs_expires_at,
        revoked: false,
    };
    if let Some(ref pg) = backend.pg {
        pg.insert_session_r3(&token_hash, &rec)
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    }
    auth.insert_session_record(token_hash, rec);

    let mut resp = (
        status,
        Json(Identity {
            user,
            expires_at: format_utc_rfc3339(expires_at),
        }),
    )
        .into_response();
    let headers = resp.headers_mut();
    apply_private_headers(headers);
    let cookie_str = format!(
        "{SESSION_COOKIE_NAME}={session_token}; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age={SESSION_IDLE_TTL_SECS}"
    );
    if let Ok(cookie_val) = HeaderValue::from_str(&cookie_str) {
        headers.append(header::SET_COOKIE, cookie_val);
    }
    if let Ok(csrf_val) = HeaderValue::from_str(&csrf_token) {
        headers.insert(CSRF_HEADER, csrf_val);
    }
    Ok(resp)
}

pub async fn register_challenge(
    auth: &AuthState,
    backend: &BackendState,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let headers = req.headers().clone();
    verify_origin(auth, &headers, trace_id)?;
    let bytes = crate::auth::read_limited_body(req, trace_id).await?;
    let body: RegisterChallengeRequest = parse_json_body(&headers, &bytes, trace_id).await?;
    if body.kind != ProofKind::Sep10 || !is_valid_stellar_strkey(&body.wallet, 'G') {
        return Err(ApiError::invalid_request(trace_id));
    }
    let _ = validate_org_name(&body.org_name, trace_id)?;
    let rec = build_sep10_or_local_challenge(
        auth,
        BOOTSTRAP_ORG_ID,
        &body.wallet,
        identity_r3::ChallengePurpose::Register,
        trace_id,
    )?;
    if let Some(ref pg) = backend.pg {
        pg.persist_auth_challenge_r3(&rec, None)
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    }
    let out = Challenge {
        id: rec.id.clone(),
        payload: rec.payload_b64.clone(),
        expires_at: format_utc_rfc3339(rec.expires_at),
    };
    auth.store_challenge(rec);
    let mut resp = Json(out).into_response();
    apply_private_headers(resp.headers_mut());
    Ok(resp)
}

pub async fn register_verify(
    auth: &AuthState,
    backend: &BackendState,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let headers = req.headers().clone();
    verify_origin(auth, &headers, trace_id)?;
    let bytes = crate::auth::read_limited_body(req, trace_id).await?;
    let body: RegisterVerifyRequest = parse_json_body(&headers, &bytes, trace_id).await?;
    if !is_valid_uuid_v4(&body.challenge_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let org_name = validate_org_name(&body.org_name, trace_id)?;
    let now = auth.now_secs();
    let ch = auth
        .challenge_record(&body.challenge_id)
        .ok_or_else(|| ApiError::session_required(trace_id))?;
    if ch.org_id != BOOTSTRAP_ORG_ID {
        return Err(ApiError::invalid_proof(trace_id));
    }
    verify_challenge_signature(
        auth,
        &ch,
        identity_r3::ChallengePurpose::Register,
        &body.signature,
        now,
        trace_id,
    )?;
    if let Some(ref pg) = backend.pg {
        let consumed = pg
            .consume_auth_challenge_r3(BOOTSTRAP_ORG_ID, &ch.id, now)
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
        if consumed.is_none() {
            return Err(ApiError::session_required(trace_id));
        }
    }
    if !auth.mark_challenge_used(&ch.id) {
        return Err(ApiError::session_required(trace_id));
    }

    let new_org_id = auth.new_uuid();
    let new_user_id = auth.new_uuid();
    let (org, user) = if let Some(ref pg) = backend.pg {
        pg.register_org_and_admin_atomic(&new_org_id, &org_name, &new_user_id, &ch.wallet, now)
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?
    } else {
        (
            Organization {
                id: new_org_id.clone(),
                name: org_name.clone(),
                created_at: format_utc_rfc3339(now),
            },
            User {
                id: new_user_id.clone(),
                org_id: new_org_id.clone(),
                wallet: ch.wallet.clone(),
                role: Role::Admin,
                enabled: true,
            },
        )
    };
    auth.seed_org(&org.id, &org.name);
    auth.seed_user(user.clone());
    backend.seed_org(&org.id, &org.name, &org.created_at);
    {
        let mut s = backend.store.write().expect("backend write lock");
        s.users.insert(user.id.clone(), user.clone());
    }
    issue_session_response(auth, backend, user, StatusCode::CREATED, now, trace_id).await
}

pub async fn invitation_challenge(
    auth: &AuthState,
    backend: &BackendState,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let headers = req.headers().clone();
    verify_origin(auth, &headers, trace_id)?;
    let bytes = crate::auth::read_limited_body(req, trace_id).await?;
    let body: InviteChallengeRequest = parse_json_body(&headers, &bytes, trace_id).await?;
    if body.kind != ProofKind::Sep10
        || !is_valid_uuid_v4(&body.org_id)
        || body.org_id == BOOTSTRAP_ORG_ID
        || !is_valid_stellar_strkey(&body.wallet, 'G')
        || !body.invite_token.starts_with("0x")
        || body.invite_token.len() != 66
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    let now = auth.now_secs();
    let token_hash = hex_prefixed(&sha256(body.invite_token.as_bytes()));

    let (invitation_id, invited_role) = if let Some(ref pg) = backend.pg {
        let Some((inv_id, inv_wallet, inv_role, exp_str, used_at, revoked_at)) = pg
            .find_invitation_by_token_hash(&body.org_id, &token_hash)
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?
        else {
            return Err(ApiError::session_required(trace_id));
        };
        let exp_secs = parse_rfc3339_utc_seconds(&exp_str).unwrap_or(0);
        if inv_wallet != body.wallet || used_at.is_some() || revoked_at.is_some() || now > exp_secs
        {
            return Err(ApiError::session_required(trace_id));
        }
        (inv_id, inv_role)
    } else {
        let store = backend.store.read().expect("backend read lock");
        let found = store
            .invitations
            .values()
            .find(|inv| {
                inv.org_id == body.org_id && ct_eq(inv.token_hash.as_bytes(), token_hash.as_bytes())
            })
            .cloned()
            .ok_or_else(|| ApiError::session_required(trace_id))?;
        let exp_secs = parse_rfc3339_utc_seconds(&found.expires_at).unwrap_or(0);
        if found.wallet != body.wallet
            || found.used_at.is_some()
            || found.revoked_at.is_some()
            || now > exp_secs
        {
            return Err(ApiError::session_required(trace_id));
        }
        (found.id, found.role)
    };

    let rec = build_sep10_or_local_challenge(
        auth,
        &body.org_id,
        &body.wallet,
        identity_r3::ChallengePurpose::AcceptInvite,
        trace_id,
    )?;
    if let Some(ref pg) = backend.pg {
        pg.persist_auth_challenge_r3(&rec, Some(&invitation_id))
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    }
    {
        let mut map = pending_invite_bindings()
            .write()
            .expect("invite binding write lock");
        map.retain(|_, v| v.expires_at >= now);
        if map.len() >= MAX_PENDING_INVITE_BINDINGS {
            return Err(ApiError::rate_limited(trace_id, 60));
        }
        map.insert(
            rec.id.clone(),
            PendingInviteBinding {
                invitation_id,
                org_id: body.org_id,
                wallet: body.wallet,
                role: invited_role,
                expires_at: rec.expires_at,
            },
        );
    }
    let out = Challenge {
        id: rec.id.clone(),
        payload: rec.payload_b64.clone(),
        expires_at: format_utc_rfc3339(rec.expires_at),
    };
    auth.store_challenge(rec);
    let mut resp = Json(out).into_response();
    apply_private_headers(resp.headers_mut());
    Ok(resp)
}

pub async fn invitation_accept(
    auth: &AuthState,
    backend: &BackendState,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let headers = req.headers().clone();
    verify_origin(auth, &headers, trace_id)?;
    let bytes = crate::auth::read_limited_body(req, trace_id).await?;
    let body: InviteAcceptRequest = parse_json_body(&headers, &bytes, trace_id).await?;
    if !is_valid_uuid_v4(&body.challenge_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let now = auth.now_secs();
    let ch = auth
        .challenge_record(&body.challenge_id)
        .ok_or_else(|| ApiError::session_required(trace_id))?;
    verify_challenge_signature(
        auth,
        &ch,
        identity_r3::ChallengePurpose::AcceptInvite,
        &body.signature,
        now,
        trace_id,
    )?;

    let cached_binding = pending_invite_bindings()
        .read()
        .expect("invite binding read lock")
        .get(&ch.id)
        .cloned();
    if let Some(ref b) = cached_binding {
        if b.org_id != ch.org_id || b.wallet != ch.wallet || now > b.expires_at {
            return Err(ApiError::session_required(trace_id));
        }
    }
    if cached_binding.is_none() && backend.pg.is_none() {
        return Err(ApiError::session_required(trace_id));
    }

    let consumed_pg = if let Some(ref pg) = backend.pg {
        let consumed = pg
            .consume_auth_challenge_r3(&ch.org_id, &ch.id, now)
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
        let Some((_, _, inv_id_opt)) = consumed else {
            return Err(ApiError::session_required(trace_id));
        };
        inv_id_opt
    } else {
        None
    };

    let binding = match cached_binding {
        Some(b) => b,
        None => {
            let Some(ref pg) = backend.pg else {
                return Err(ApiError::session_required(trace_id));
            };
            let Some(inv_id) = consumed_pg else {
                return Err(ApiError::session_required(trace_id));
            };
            let Some((inv_wallet, inv_role)) = pg
                .lookup_challenge_invite_role_r3(&ch.org_id, &inv_id)
                .await
                .map_err(|_| ApiError::dependency_unavailable(trace_id))?
            else {
                return Err(ApiError::session_required(trace_id));
            };
            if inv_wallet != ch.wallet {
                return Err(ApiError::session_required(trace_id));
            }
            PendingInviteBinding {
                invitation_id: inv_id,
                org_id: ch.org_id.clone(),
                wallet: ch.wallet.clone(),
                role: inv_role,
                expires_at: ch.expires_at,
            }
        }
    };
    if !auth.mark_challenge_used(&ch.id) {
        return Err(ApiError::session_required(trace_id));
    }

    let new_user_id = auth.new_uuid();
    let user = if let Some(ref pg) = backend.pg {
        pg.accept_invitation_atomic(
            &binding.org_id,
            &binding.invitation_id,
            &binding.wallet,
            &new_user_id,
            now,
        )
        .await
        .map_err(|_| ApiError::dependency_unavailable(trace_id))?
        .ok_or_else(|| state_conflict(trace_id))?
    } else {
        let mut s = backend.store.write().expect("backend write lock");
        let inv = s
            .invitations
            .get_mut(&binding.invitation_id)
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        let exp_secs = parse_rfc3339_utc_seconds(&inv.expires_at).unwrap_or(0);
        if inv.org_id != binding.org_id
            || inv.wallet != binding.wallet
            || inv.used_at.is_some()
            || inv.revoked_at.is_some()
            || now > exp_secs
        {
            return Err(state_conflict(trace_id));
        }
        inv.used_at = Some(format_utc_rfc3339(now));
        let u = User {
            id: new_user_id,
            org_id: binding.org_id.clone(),
            wallet: binding.wallet.clone(),
            role: binding.role,
            enabled: true,
        };
        s.users.insert(u.id.clone(), u.clone());
        u
    };

    pending_invite_bindings()
        .write()
        .expect("invite binding write lock")
        .remove(&ch.id);
    auth.seed_user(user.clone());
    if backend.pg.is_some() {
        let mut s = backend.store.write().expect("backend write lock");
        if let Some(inv) = s.invitations.get_mut(&binding.invitation_id) {
            inv.used_at = Some(format_utc_rfc3339(now));
        }
        s.users.insert(user.id.clone(), user.clone());
    }
    issue_session_response(auth, backend, user, StatusCode::OK, now, trace_id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{handle_challenge, handle_logout, handle_verify, sign_local_challenge};
    use crate::org_r3::CreatedInvitation;
    use crate::router_with_backend;
    use axum::body::to_bytes;
    use axum::http::header;
    use ed25519_dalek::Signer;
    use stellar_xdr::curr::{
        DecoratedSignature, Hash, Limits, ReadXdr, Signature, SignatureHint, TransactionEnvelope,
        TransactionSignaturePayload, TransactionSignaturePayloadTaggedTransaction, WriteXdr,
    };

    async fn spawn_api(app: axum::Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        format!("http://{addr}")
    }

    fn sign_sep10_xdr(unsigned_b64: &str, secret: &[u8; 32]) -> String {
        let sk = SigningKey::from_bytes(secret);
        let pk = sk.verifying_key().to_bytes();
        let limits = Limits::len(16_384);
        let mut env = TransactionEnvelope::from_xdr_base64(unsigned_b64, limits.clone()).unwrap();
        if let TransactionEnvelope::Tx(ref mut v1) = env {
            let payload = TransactionSignaturePayload {
                network_id: Hash(sha256(identity_r3::STELLAR_TESTNET_PASSPHRASE.as_bytes())),
                tagged_transaction: TransactionSignaturePayloadTaggedTransaction::Tx(v1.tx.clone()),
            };
            let raw = payload.to_xdr(limits.clone()).unwrap();
            let sig = sk.sign(&sha256(&raw));
            let mut hint = [0u8; 4];
            hint.copy_from_slice(&pk[28..32]);
            let mut sigs = v1.signatures.to_vec();
            sigs.push(DecoratedSignature {
                hint: SignatureHint(hint),
                signature: Signature(sig.to_bytes().to_vec().try_into().unwrap()),
            });
            v1.signatures = sigs.try_into().unwrap();
        }
        env.to_xdr_base64(limits).unwrap()
    }

    fn strkey_from_secret(secret: &[u8; 32]) -> String {
        let pk = SigningKey::from_bytes(secret).verifying_key().to_bytes();
        stellar_strkey::ed25519::PublicKey(pk).to_string()
    }

    #[tokio::test]
    async fn testnet_register_and_accept_invite_roundtrip_and_negatives() {
        let origin = "https://orbitra.79-137-204-191.nip.io";
        let now = 1_797_600_000u64;
        let founder_sk = [0x31u8; 32];
        let invitee_sk = [0x32u8; 32];
        let wrong_sk = [0x33u8; 32];
        let founder_g = strkey_from_secret(&founder_sk);
        let invitee_g = strkey_from_secret(&invitee_sk);
        let wrong_g = strkey_from_secret(&wrong_sk);

        let mut auth = AuthState::empty(origin);
        auth.mode = Mode::Testnet;
        auth.set_fixed_now_secs(now);
        let backend = BackendState::empty();
        let base = spawn_api(router_with_backend(auth.clone(), Some(backend.clone()))).await;
        let client = reqwest::Client::new();

        // Missing signing key fails closed 503
        let r_unavail = client
            .post(format!("{base}/api/v1/auth/register/challenge"))
            .header("Origin", origin)
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"wallet":"{founder_g}","orgName":"Alpha Treasury"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(r_unavail.status(), reqwest::StatusCode::SERVICE_UNAVAILABLE);

        auth.set_auth_signing_secret_for_test([0x99u8; 32]);

        // Bootstrap sentinel org cannot be used for standard LOGIN
        let mut h = axum::http::HeaderMap::new();
        h.insert(header::ORIGIN, origin.parse().unwrap());
        h.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
        let login_err = handle_challenge(
            &auth,
            &h,
            format!(r#"{{"orgId":"{BOOTSTRAP_ORG_ID}","wallet":"{founder_g}","kind":"SEP10"}}"#)
                .as_bytes(),
            "tr-boot",
        )
        .await
        .unwrap_err();
        assert_eq!(login_err.status, StatusCode::NOT_FOUND);

        // Full REGISTER flow with real SEP-10 sequence-0 XDR
        let ch: Challenge = client
            .post(format!("{base}/api/v1/auth/register/challenge"))
            .header("Origin", origin)
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"wallet":"{founder_g}","orgName":"Alpha Treasury"}}"#
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let signed = sign_sep10_xdr(&ch.payload, &founder_sk);
        let r_reg = client
            .post(format!("{base}/api/v1/auth/register/verify"))
            .header("Origin", origin)
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"challengeId":"{}","signature":"{signed}","orgName":"Alpha Treasury"}}"#,
                ch.id
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(r_reg.status(), reqwest::StatusCode::CREATED);
        let cookie = r_reg
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let csrf = r_reg
            .headers()
            .get(CSRF_HEADER)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        let identity: Identity = r_reg.json().await.unwrap();
        assert_eq!(identity.user.role, Role::Admin);
        let org_id = identity.user.org_id.clone();

        // Replay of REGISTER challenge rejected 401
        let r_replay = client
            .post(format!("{base}/api/v1/auth/register/verify"))
            .header("Origin", origin)
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"challengeId":"{}","signature":"{signed}","orgName":"Alpha Treasury"}}"#,
                ch.id
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(r_replay.status(), reqwest::StatusCode::UNAUTHORIZED);

        // Create invitation for invitee_g
        let exp_ok = format_utc_rfc3339(now + 3600);
        let created: CreatedInvitation = client
            .post(format!("{base}/api/v1/organizations/{org_id}/invitations"))
            .header("Origin", origin)
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "44444444-4444-4444-8444-444444444401")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"wallet":"{invitee_g}","role":"OPERATOR","expiresAt":"{exp_ok}"}}"#
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();

        // Wrong wallet returns uniform 401 (no invite-token enumeration leak)
        let r_wrong_w = client
            .post(format!("{base}/api/v1/auth/invitations/challenge"))
            .header("Origin", origin)
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"orgId":"{org_id}","wallet":"{wrong_g}","inviteToken":"{}"}}"#,
                created.token
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(r_wrong_w.status(), reqwest::StatusCode::UNAUTHORIZED);

        // Valid invite challenge + accept
        let inv_ch: Challenge = client
            .post(format!("{base}/api/v1/auth/invitations/challenge"))
            .header("Origin", origin)
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"orgId":"{org_id}","wallet":"{invitee_g}","inviteToken":"{}"}}"#,
                created.token
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let inv_sig = sign_sep10_xdr(&inv_ch.payload, &invitee_sk);
        let r_acc = client
            .post(format!("{base}/api/v1/auth/invitations/accept"))
            .header("Origin", origin)
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"challengeId":"{}","signature":"{inv_sig}"}}"#,
                inv_ch.id
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(r_acc.status(), reqwest::StatusCode::OK);
        let inv_id: Identity = r_acc.json().await.unwrap();
        assert_eq!(inv_id.user.org_id, org_id);
        assert_eq!(inv_id.user.role, Role::Operator);

        // Double-accept with same invite token returns uniform 401
        let r_reuse = client
            .post(format!("{base}/api/v1/auth/invitations/challenge"))
            .header("Origin", origin)
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"orgId":"{org_id}","wallet":"{invitee_g}","inviteToken":"{}"}}"#,
                created.token
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(r_reuse.status(), reqwest::StatusCode::UNAUTHORIZED);

        // Logout local sanity check stays intact
        let auth_local = AuthState::empty("http://localhost:3000");
        auth_local.set_fixed_now_secs(now);
        auth_local.seed_org(&org_id, "Alpha");
        auth_local.seed_user(inv_id.user.clone());
        let mut hl = axum::http::HeaderMap::new();
        hl.insert(header::ORIGIN, "http://localhost:3000".parse().unwrap());
        hl.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
        let lc_resp = handle_challenge(
            &auth_local,
            &hl,
            format!(r#"{{"orgId":"{org_id}","wallet":"{invitee_g}","kind":"SEP10"}}"#).as_bytes(),
            "tr-lc",
        )
        .await
        .unwrap();
        let lc: Challenge =
            serde_json::from_slice(&to_bytes(lc_resp.into_body(), 16_384).await.unwrap()).unwrap();
        let lsig = sign_local_challenge(&invitee_g, &lc.payload);
        let lv = handle_verify(
            &auth_local,
            &hl,
            format!(r#"{{"challengeId":"{}","signature":"{lsig}"}}"#, lc.id).as_bytes(),
            "tr-lv",
        )
        .await
        .unwrap();
        let lcookie = lv
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let lcsrf = lv
            .headers()
            .get(CSRF_HEADER)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        hl.insert(header::COOKIE, lcookie.parse().unwrap());
        hl.insert(CSRF_HEADER, lcsrf.parse().unwrap());
        hl.insert(
            "idempotency-key",
            "55555555-5555-4555-8555-555555555501".parse().unwrap(),
        );
        assert!(handle_logout(&auth_local, &hl, b"{}", "tr-lo").is_ok());
    }

    #[tokio::test]
    #[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
    async fn live_pg_r3_register_accept_invite_and_session_rls() {
        let db_url = std::env::var("ORBITRA_TEST_DATABASE_URL")
            .expect("ORBITRA_TEST_DATABASE_URL must be set for ignored PG tests");
        let pg = crate::pg::PgStore::connect(&db_url)
            .await
            .expect("connect pg");
        pg.ensure_schema().await.expect("ensure schema");

        let now = 1_797_600_000u64;
        let founder_g = strkey_from_secret(&[0x41u8; 32]);
        let invitee_g = strkey_from_secret(&[0x42u8; 32]);
        let auth = AuthState::empty("http://localhost:3000");
        auth.set_fixed_now_secs(now);
        let reg_org_id = auth.new_uuid();
        let reg_user_id = auth.new_uuid();

        let (_org, _admin) = pg
            .register_org_and_admin_atomic(&reg_org_id, "PG Reg Org", &reg_user_id, &founder_g, now)
            .await
            .expect("register org and admin");

        let ch = build_sep10_or_local_challenge(
            &auth,
            BOOTSTRAP_ORG_ID,
            &founder_g,
            identity_r3::ChallengePurpose::Register,
            "tr-pg",
        )
        .unwrap();
        pg.persist_auth_challenge_r3(&ch, None)
            .await
            .expect("persist challenge");
        assert!(pg
            .consume_auth_challenge_r3(BOOTSTRAP_ORG_ID, &ch.id, now)
            .await
            .unwrap()
            .is_some());
        assert!(pg
            .consume_auth_challenge_r3(BOOTSTRAP_ORG_ID, &ch.id, now)
            .await
            .unwrap()
            .is_none());

        let token_hash = sha256(b"pg-session-token-1");
        let rec = SessionRecord {
            id: auth.new_uuid(),
            org_id: reg_org_id.clone(),
            user_id: reg_user_id.clone(),
            csrf_token: hex_prefixed(&sha256(b"csrf-1")),
            created_at: now,
            last_seen_at: now,
            idle_expires_at: now + 900,
            abs_expires_at: now + 28_800,
            revoked: false,
        };
        pg.insert_session_r3(&token_hash, &rec)
            .await
            .expect("insert session");
        pg.revoke_session_r3(&reg_org_id, &token_hash)
            .await
            .expect("revoke session");

        let inv_id = auth.new_uuid();
        let inv_hash = hex_prefixed(&sha256(b"0xinvtoken"));
        let mut tx = pg.pool().begin().await.unwrap();
        sqlx::query("SELECT set_config('orbitra.org', $1, true)")
            .bind(&reg_org_id)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("SET LOCAL ROLE orbitra_runtime")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO orb_invitation (id, org_id, wallet, role, token_hash, created_by_user_id, expires_at, created_at) \
             VALUES ($1::uuid, $2::uuid, $3, 'AUDITOR', $4, $5::uuid, $6::timestamptz, $7::timestamptz)",
        )
        .bind(&inv_id)
        .bind(&reg_org_id)
        .bind(&invitee_g)
        .bind(&inv_hash)
        .bind(&reg_user_id)
        .bind(format_utc_rfc3339(now + 3600))
        .bind(format_utc_rfc3339(now))
        .execute(&mut *tx)
        .await
        .expect("insert invitation");
        tx.commit().await.unwrap();

        let accepted = pg
            .accept_invitation_atomic(&reg_org_id, &inv_id, &invitee_g, &auth.new_uuid(), now)
            .await
            .expect("accept invite")
            .expect("must succeed first time");
        assert_eq!(accepted.role, Role::Auditor);
        assert!(pg
            .accept_invitation_atomic(&reg_org_id, &inv_id, &invitee_g, &auth.new_uuid(), now)
            .await
            .expect("second accept")
            .is_none());
    }
}
