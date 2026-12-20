use axum::{
    extract::Request,
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use orbitra_rail_common::{Identity, Role, User};
use serde::{Deserialize, Serialize};

use crate::auth::{
    apply_private_headers, extract_session_token, format_utc_rfc3339, hex_prefixed,
    is_valid_stellar_strkey, is_valid_uuid_v4, parse_json_body, sha256, ApiError, AuthState,
    Permission, BOOTSTRAP_ORG_ID, CSRF_HEADER, SESSION_COOKIE_NAME, SESSION_IDLE_TTL_SECS,
};
use crate::treasury::{
    auth_mutation, auth_read_fresh, json_private_response, lookup_idem, parse_rfc3339_utc_seconds,
    save_idem, serialize_json_str, state_conflict, BackendState, InvitationRecord,
};

const MAX_INVITE_TTL_SECS: u64 = 86_400;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SelectOrgRequest {
    pub org_id: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateInvitationRequest {
    pub wallet: String,
    pub role: Role,
    pub expires_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvitationSummary {
    pub id: String,
    pub org_id: String,
    pub wallet: String,
    pub role: Role,
    pub expires_at: String,
    pub used_at: Option<String>,
    pub revoked_at: Option<String>,
    pub created_at: String,
}

impl From<&InvitationRecord> for InvitationSummary {
    fn from(rec: &InvitationRecord) -> Self {
        Self {
            id: rec.id.clone(),
            org_id: rec.org_id.clone(),
            wallet: rec.wallet.clone(),
            role: rec.role.clone(),
            expires_at: rec.expires_at.clone(),
            used_at: rec.used_at.clone(),
            revoked_at: rec.revoked_at.clone(),
            created_at: rec.created_at.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedInvitation {
    pub invitation: InvitationSummary,
    pub token: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListResponse<T> {
    pub items: Vec<T>,
}

pub async fn select_organization(
    auth: &AuthState,
    backend: &BackendState,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(auth, backend, req, Permission::Member, true, None, trace_id).await?;
    let body: SelectOrgRequest = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if !is_valid_uuid_v4(&body.org_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if body.org_id == BOOTSTRAP_ORG_ID {
        return Err(ApiError::forbidden(trace_id));
    }
    let old_token = extract_session_token(&ctx.headers)
        .ok()
        .flatten()
        .ok_or_else(|| ApiError::session_required(trace_id))?;
    let (new_session, new_token) =
        auth.switch_session_org(&old_token, &ctx.session.user.wallet, &body.org_id, trace_id)?;
    let identity = Identity {
        user: new_session.user,
        expires_at: format_utc_rfc3339(new_session.expires_at),
    };
    let mut resp = Json(identity).into_response();
    let headers = resp.headers_mut();
    apply_private_headers(headers);
    let cookie = format!(
        "{SESSION_COOKIE_NAME}={new_token}; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age={SESSION_IDLE_TTL_SECS}"
    );
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        headers.append(header::SET_COOKIE, val);
    }
    if let Ok(val) = HeaderValue::from_str(&new_session.csrf_token) {
        headers.insert(CSRF_HEADER, val);
    }
    Ok(resp)
}

pub async fn list_members(
    auth: &AuthState,
    backend: &BackendState,
    org_id: &str,
    headers: &axum::http::HeaderMap,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Admin, false, trace_id).await?;
    if !is_valid_uuid_v4(org_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if org_id == BOOTSTRAP_ORG_ID {
        return Err(ApiError::not_found(trace_id));
    }
    if session.user.org_id != org_id {
        return Err(ApiError::not_found(trace_id));
    }
    let mut items: Vec<User> = backend
        .store
        .read()
        .expect("backend read lock")
        .users
        .values()
        .filter(|u| u.org_id == org_id)
        .cloned()
        .collect();
    if items.is_empty() {
        items = auth.list_org_users(org_id);
    }
    items.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(json_private_response(
        StatusCode::OK,
        &ListResponse { items },
    ))
}

pub async fn list_invitations(
    auth: &AuthState,
    backend: &BackendState,
    org_id: &str,
    headers: &axum::http::HeaderMap,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session =
        auth_read_fresh(auth, backend, headers, Permission::Admin, false, trace_id).await?;
    if !is_valid_uuid_v4(org_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if org_id == BOOTSTRAP_ORG_ID {
        return Err(ApiError::not_found(trace_id));
    }
    if session.user.org_id != org_id {
        return Err(ApiError::not_found(trace_id));
    }
    let mut items: Vec<InvitationSummary> = backend
        .store
        .read()
        .expect("backend read lock")
        .invitations
        .values()
        .filter(|inv| inv.org_id == org_id)
        .map(InvitationSummary::from)
        .collect();
    items.sort_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(json_private_response(
        StatusCode::OK,
        &ListResponse { items },
    ))
}

pub async fn create_invitation(
    auth: &AuthState,
    backend: &BackendState,
    org_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(auth, backend, req, Permission::Admin, true, None, trace_id).await?;
    if !is_valid_uuid_v4(org_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if org_id == BOOTSTRAP_ORG_ID {
        return Err(ApiError::not_found(trace_id));
    }
    if ctx.session.user.org_id != org_id {
        return Err(ApiError::not_found(trace_id));
    }
    let body: CreateInvitationRequest =
        parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "createInvitation", trace_id)? {
        return Ok(cached);
    }
    if !is_valid_stellar_strkey(&body.wallet, 'G') || body.role == Role::Public {
        return Err(ApiError::invalid_request(trace_id));
    }
    let now = auth.now_secs();
    let expires_at_secs = parse_rfc3339_utc_seconds(&body.expires_at)
        .map_err(|_| ApiError::invalid_request(trace_id))?;
    if expires_at_secs <= now || expires_at_secs > now.saturating_add(MAX_INVITE_TTL_SECS) {
        return Err(ApiError::invalid_request(trace_id));
    }

    let mut token_raw = [0u8; 32];
    getrandom::getrandom(&mut token_raw).map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    let token_hex = hex_prefixed(&token_raw);
    let token_hash = hex_prefixed(&sha256(token_hex.as_bytes()));
    let inv_id = auth.new_uuid();
    let now_str = format_utc_rfc3339(now);
    let expires_str = format_utc_rfc3339(expires_at_secs);
    let rec = InvitationRecord {
        id: inv_id.clone(),
        org_id: org_id.to_owned(),
        wallet: body.wallet,
        role: body.role,
        token_hash,
        created_by_user_id: ctx.session.user.id.clone(),
        expires_at: expires_str,
        expires_at_secs,
        used_at: None,
        revoked_at: None,
        created_at: now_str,
    };
    let summary = InvitationSummary::from(&rec);
    {
        let mut s = backend.store.write().expect("backend write lock");
        s.invitations.insert(inv_id, rec);
    }
    let out = CreatedInvitation {
        invitation: summary,
        token: token_hex,
    };
    let resp_json = serialize_json_str(&out, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "createInvitation",
        StatusCode::CREATED,
        resp_json,
    );
    Ok(json_private_response(StatusCode::CREATED, &out))
}

pub async fn revoke_invitation(
    auth: &AuthState,
    backend: &BackendState,
    org_id: &str,
    invitation_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(auth, backend, req, Permission::Admin, true, None, trace_id).await?;
    if !is_valid_uuid_v4(org_id) || !is_valid_uuid_v4(invitation_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if ctx.session.user.org_id != org_id {
        return Err(ApiError::not_found(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "revokeInvitation", trace_id)? {
        return Ok(cached);
    }
    let now_str = format_utc_rfc3339(auth.now_secs());
    let summary = {
        let mut s = backend.store.write().expect("backend write lock");
        let rec = s
            .invitations
            .get_mut(invitation_id)
            .filter(|inv| inv.org_id == org_id)
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        if rec.used_at.is_some() || rec.revoked_at.is_some() {
            return Err(state_conflict(trace_id));
        }
        rec.revoked_at = Some(now_str);
        InvitationSummary::from(&*rec)
    };
    let resp_json = serialize_json_str(&summary, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "revokeInvitation",
        StatusCode::OK,
        resp_json,
    );
    Ok(json_private_response(StatusCode::OK, &summary))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{handle_challenge, handle_verify, sign_local_challenge, CSRF_HEADER};
    use crate::router_with_backend;
    use axum::body::to_bytes;
    use axum::http::header;

    async fn spawn_api(app: axum::Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        format!("http://{addr}")
    }

    async fn login_local(auth: &AuthState, org_id: &str, wallet: &str) -> (String, String) {
        let ch_body = format!(r#"{{"orgId":"{org_id}","wallet":"{wallet}","kind":"SEP10"}}"#);
        let mut h = axum::http::HeaderMap::new();
        h.insert(header::ORIGIN, "http://localhost:3000".parse().unwrap());
        h.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
        let ch_resp = handle_challenge(auth, &h, ch_body.as_bytes(), "tr-ch")
            .await
            .expect("challenge");
        let ch_bytes = to_bytes(ch_resp.into_body(), 16_384).await.unwrap();
        let ch: orbitra_rail_common::Challenge = serde_json::from_slice(&ch_bytes).unwrap();
        let sig = sign_local_challenge(wallet, &ch.payload);
        let vf_body = format!(r#"{{"challengeId":"{}","signature":"{sig}"}}"#, ch.id);
        let vf_resp = handle_verify(auth, &h, vf_body.as_bytes(), "tr-vf")
            .await
            .expect("verify");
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
    async fn invitations_members_and_select_org_enforce_scope_and_single_use() {
        let org_a = "00000000-0000-4000-8000-000000000001";
        let org_b = "00000000-0000-4000-8000-000000000002";
        let admin_wallet = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H";
        let invitee_wallet = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
        let now = 1_797_600_000u64;

        let auth = AuthState::empty("http://localhost:3000");
        auth.set_fixed_now_secs(now);
        auth.seed_org(org_a, "Org A");
        auth.seed_org(org_b, "Org B");
        auth.seed_user(User {
            id: "00000000-0000-4000-8000-000000000011".to_owned(),
            org_id: org_a.to_owned(),
            wallet: admin_wallet.to_owned(),
            role: Role::Admin,
            enabled: true,
        });
        auth.seed_user(User {
            id: "00000000-0000-4000-8000-000000000012".to_owned(),
            org_id: org_b.to_owned(),
            wallet: admin_wallet.to_owned(),
            role: Role::Operator,
            enabled: true,
        });

        let backend = BackendState::empty();
        backend.seed_org(org_a, "Org A", &format_utc_rfc3339(now));
        backend.seed_org(org_b, "Org B", &format_utc_rfc3339(now));
        let base = spawn_api(router_with_backend(auth.clone(), Some(backend))).await;
        let client = reqwest::Client::new();

        let (cookie, csrf) = login_local(&auth, org_a, admin_wallet).await;
        let exp_ok = format_utc_rfc3339(now + 3600);
        let exp_too_far = format_utc_rfc3339(now + 90_000);

        let r_bad = client
            .post(format!("{base}/api/v1/organizations/{org_a}/invitations"))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "11111111-1111-4111-8111-111111111101")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"wallet":"{invitee_wallet}","role":"OPERATOR","expiresAt":"{exp_too_far}"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(r_bad.status(), reqwest::StatusCode::BAD_REQUEST);

        let r_create = client
            .post(format!("{base}/api/v1/organizations/{org_a}/invitations"))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "11111111-1111-4111-8111-111111111102")
            .header("Content-Type", "application/json")
            .body(format!(
                r#"{{"wallet":"{invitee_wallet}","role":"OPERATOR","expiresAt":"{exp_ok}"}}"#
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(r_create.status(), reqwest::StatusCode::CREATED);
        let body_create: CreatedInvitation = r_create.json().await.unwrap();
        assert!(body_create.token.starts_with("0x"));

        let r_list = client
            .get(format!("{base}/api/v1/organizations/{org_a}/invitations"))
            .header("Cookie", &cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(r_list.status(), reqwest::StatusCode::OK);
        let raw_list = r_list.text().await.unwrap();
        assert!(!raw_list.contains(&body_create.token));
        assert!(!raw_list.contains("tokenHash"));

        let r_cross = client
            .get(format!("{base}/api/v1/organizations/{org_b}/invitations"))
            .header("Cookie", &cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(r_cross.status(), reqwest::StatusCode::NOT_FOUND);

        let r_members = client
            .get(format!("{base}/api/v1/organizations/{org_a}/members"))
            .header("Cookie", &cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(r_members.status(), reqwest::StatusCode::OK);
        let members: ListResponse<User> = r_members.json().await.unwrap();
        assert_eq!(members.items.len(), 1);
        assert_eq!(members.items[0].wallet, admin_wallet);

        let r_rev = client
            .delete(format!(
                "{base}/api/v1/organizations/{org_a}/invitations/{}",
                body_create.invitation.id
            ))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "11111111-1111-4111-8111-111111111103")
            .send()
            .await
            .unwrap();
        assert_eq!(r_rev.status(), reqwest::StatusCode::OK);

        let r_rev2 = client
            .delete(format!(
                "{base}/api/v1/organizations/{org_a}/invitations/{}",
                body_create.invitation.id
            ))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "11111111-1111-4111-8111-111111111104")
            .send()
            .await
            .unwrap();
        assert_eq!(r_rev2.status(), reqwest::StatusCode::CONFLICT);

        let r_sw = client
            .post(format!("{base}/api/v1/auth/select-organization"))
            .header("Origin", "http://localhost:3000")
            .header("Cookie", &cookie)
            .header(CSRF_HEADER, &csrf)
            .header("idempotency-key", "11111111-1111-4111-8111-111111111105")
            .header("Content-Type", "application/json")
            .body(format!(r#"{{"orgId":"{org_b}"}}"#))
            .send()
            .await
            .unwrap();
        assert_eq!(r_sw.status(), reqwest::StatusCode::OK);
        let new_csrf = r_sw
            .headers()
            .get(CSRF_HEADER)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        assert_ne!(new_csrf, csrf);
        let new_id: Identity = r_sw.json().await.unwrap();
        assert_eq!(new_id.user.org_id, org_b);
        assert_eq!(new_id.user.role, Role::Operator);
    }
}
