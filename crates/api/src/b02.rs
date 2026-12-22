//! GOV-10 (T-GOV10): organization -> treasury role inheritance.
//!
//! Rules (financial/identity boundary, fail closed):
//! * The organization role is the ceiling. Nothing here can widen it.
//! * A treasury grant can only narrow a member to a read-only AUDITOR view of that one treasury.
//! * No grant = legacy behaviour (the org role applies to every treasury of the org).
//! * An org member never reaches another org's objects: unknown and foreign ids are both 404.
//! * A narrowed member can read but never mutate, so a viewer never inherits signer powers.

use crate::auth::{extract_session_token, role_permits, ApiError, Permission};
use crate::treasury::{AppState, BackendState};
use crate::{check_authenticated_mutation, check_treasury_scope, is_valid_uuid_v4};
use axum::extract::{FromRequestParts, Path, RawPathParams, Request, State};
use axum::http::{Method, StatusCode};
use axum::response::Response;
use orbitra_rail_common::{Role, User};
use std::collections::BTreeSet;
use std::sync::{OnceLock, RwLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denial {
    NotFound,
    Forbidden,
}

/// Roles a treasury grant may carry. Viewer-only by design: narrowing must be enforceable without
/// knowing each route's permission, so it is "read-only, no mutation at all".
pub fn grantable(role: &Role) -> bool {
    matches!(role, Role::Auditor)
}

/// True when `grant` is a legal narrowing under `org_role` (every permission of the grant is already
/// held by the org role, and the grant is viewer-only).
pub fn within_ceiling(org_role: &Role, grant: &Role) -> bool {
    use Permission::*;
    grantable(grant)
        && [Member, HumanRead, HumanAuditExport]
            .into_iter()
            .all(|p| !role_permits(grant, p) || role_permits(org_role, p))
        && matches!(org_role, Role::Admin | Role::Operator | Role::Auditor)
}

/// The role that applies to one treasury. A stored grant above the ceiling fails closed.
pub fn effective_role(org_role: &Role, grant: Option<&Role>) -> Result<Role, Denial> {
    match grant {
        None => Ok(org_role.clone()),
        Some(g) if within_ceiling(org_role, g) => Ok(g.clone()),
        Some(_) => Err(Denial::Forbidden),
    }
}

/// Object boundary: foreign org is indistinguishable from missing; then the narrowed role must permit `perm`.
pub fn authorize(
    caller_org: &str,
    object_org: Option<&str>,
    org_role: &Role,
    grant: Option<&Role>,
    perm: Permission,
) -> Result<(), Denial> {
    if object_org != Some(caller_org) {
        return Err(Denial::NotFound);
    }
    let eff = effective_role(org_role, grant)?;
    if role_permits(&eff, perm) {
        Ok(())
    } else {
        Err(Denial::Forbidden)
    }
}

type Key = (String, String, String);

fn cache() -> &'static RwLock<BTreeSet<Key>> {
    static C: OnceLock<RwLock<BTreeSet<Key>>> = OnceLock::new();
    C.get_or_init(|| RwLock::new(BTreeSet::new()))
}

fn loaded_orgs() -> &'static RwLock<BTreeSet<String>> {
    static C: OnceLock<RwLock<BTreeSet<String>>> = OnceLock::new();
    C.get_or_init(|| RwLock::new(BTreeSet::new()))
}

pub fn has_grant(org: &str, treasury: &str, user: &str) -> bool {
    cache()
        .read()
        .map(|c| c.contains(&(org.to_owned(), treasury.to_owned(), user.to_owned())))
        .unwrap_or(true) // poisoned lock: fail closed to the narrower view
}

pub(crate) fn set_grant(org: &str, treasury: &str, user: &str, on: bool) {
    if let Ok(mut c) = cache().write() {
        let k = (org.to_owned(), treasury.to_owned(), user.to_owned());
        if on {
            c.insert(k);
        } else {
            c.remove(&k);
        }
    }
}

/// Load one org's persisted grants once per process. Failure leaves the org unloaded so the next
/// request retries; the gate reports 503 meanwhile instead of treating the org as un-narrowed.
async fn ensure_loaded(backend: Option<&BackendState>, org: &str) -> Result<(), ()> {
    if loaded_orgs()
        .read()
        .map(|l| l.contains(org))
        .unwrap_or(false)
    {
        return Ok(());
    }
    if let Some(pg) = backend.and_then(|b| b.pg.as_ref()) {
        let rows = pg.list_treasury_members(org).await.map_err(|_| ())?;
        for (t, u) in rows {
            set_grant(org, &t, &u, true);
        }
    }
    if let Ok(mut l) = loaded_orgs().write() {
        l.insert(org.to_owned());
    }
    Ok(())
}

/// Refuse a mutation of `treasury` by a member narrowed on it. Handlers that reach a treasury through
/// another object (intent, preparation, quote body) call this once the object's treasury is known.
pub async fn check_write(
    backend: Option<&BackendState>,
    org: &str,
    user: &str,
    treasury: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    ensure_loaded(backend, org)
        .await
        .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
    if has_grant(org, treasury, user) {
        return Err(ApiError::forbidden(trace_id));
    }
    Ok(())
}

pub async fn check_preparation_write(
    backend: &BackendState,
    user: &User,
    preparation_id: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    let treasury_id = {
        let s = backend.store.read().expect("backend read lock");
        s.preparations
            .get(preparation_id)
            .filter(|p| p.org_id == user.org_id)
            .map(|p| p.treasury_id.clone())
            .ok_or_else(|| ApiError::not_found(trace_id))?
    };
    check_write(
        Some(backend),
        &user.org_id,
        &user.id,
        &treasury_id,
        trace_id,
    )
    .await
}

/// Middleware for every `/treasuries/{treasuryId}` route: a narrowed member may only read the treasury.
/// Uses the router's own decoded parameter, so an encoded id cannot differ from what the handler sees.
/// A foreign id carries no grant of the caller's org and falls through to the handlers' 404.
pub async fn grant_gate(
    State(state): State<AppState>,
    request: Request,
    next: axum::middleware::Next,
) -> Response {
    if matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    ) {
        return next.run(request).await;
    }
    let (mut parts, body) = request.into_parts();
    let treasury = RawPathParams::from_request_parts(&mut parts, &state)
        .await
        .ok()
        .and_then(|p| {
            p.iter()
                .find(|(k, _)| *k == "treasuryId")
                .map(|(_, v)| v.to_owned())
        });
    let request = Request::from_parts(parts, body);
    let session = extract_session_token(request.headers())
        .ok()
        .flatten()
        .and_then(|tok| state.auth.session_record_by_token(&tok));
    if let (Some(treasury), Some(rec)) = (treasury, session) {
        let t = state.auth.next_trace_id();
        if let Err(e) = check_write(
            state.backend.as_ref(),
            &rec.org_id,
            &rec.user_id,
            &treasury,
            &t,
        )
        .await
        {
            return axum::response::IntoResponse::into_response(e);
        }
    }
    next.run(request).await
}

fn json(status: StatusCode, v: serde_json::Value) -> Response {
    crate::auth::json_cached_response(status, v.to_string())
}

pub async fn list_members(
    State(state): State<AppState>,
    Path(treasury_id): Path<String>,
    headers: axum::http::HeaderMap,
) -> Result<Response, ApiError> {
    let t = state.auth.next_trace_id();
    let s = crate::check_authenticated_read(&state.auth, &headers, Permission::Admin, false, &t)?;
    check_treasury_scope(&state.auth, &s.user.org_id, &treasury_id, &t)?;
    ensure_loaded(state.backend.as_ref(), &s.user.org_id)
        .await
        .map_err(|_| ApiError::dependency_unavailable(t.clone()))?;
    let items: Vec<_> = state
        .auth
        .list_org_users(&s.user.org_id)
        .into_iter()
        .filter(|u| has_grant(&s.user.org_id, &treasury_id, &u.id))
        .map(|u| serde_json::json!({"userId": u.id, "role": "AUDITOR"}))
        .collect();
    Ok(json(StatusCode::OK, serde_json::json!({"items": items})))
}

async fn member_write(
    state: AppState,
    treasury_id: String,
    user_id: String,
    req: Request,
    grant: bool,
) -> Result<Response, ApiError> {
    let t = state.auth.next_trace_id();
    let ctx = check_authenticated_mutation(
        &state.auth,
        req,
        Permission::Admin,
        true,
        Some(&treasury_id),
        &t,
    )
    .await?;
    let org = ctx.session.user.org_id.clone();
    check_treasury_scope(&state.auth, &org, &treasury_id, &t)?;
    if !is_valid_uuid_v4(&user_id) {
        return Err(ApiError::invalid_request(t));
    }
    // The member must belong to the same org; a foreign or unknown id is a 404, never a hint.
    let target = state
        .auth
        .list_org_users(&org)
        .into_iter()
        .find(|u| u.id == user_id)
        .ok_or_else(|| ApiError::not_found(t.clone()))?;
    if grant {
        let body: serde_json::Value = serde_json::from_slice(&ctx.body_bytes)
            .map_err(|_| ApiError::invalid_request(t.clone()))?;
        let want = body.get("role").and_then(|r| r.as_str());
        if want != Some("AUDITOR") || !within_ceiling(&target.role, &Role::Auditor) {
            return Err(ApiError::invalid_request(t));
        }
    }
    let Some(pg) = state.backend.as_ref().and_then(|b| b.pg.as_ref()) else {
        // No durable store: a grant that would vanish on restart must not be reported as set.
        if state.backend.is_some() {
            return Err(ApiError::dependency_unavailable(t));
        }
        set_grant(&org, &treasury_id, &user_id, grant);
        return Ok(json(
            StatusCode::OK,
            serde_json::json!({"userId": user_id, "role": if grant {"AUDITOR"} else {"NONE"}}),
        ));
    };
    let ok = if grant {
        pg.upsert_treasury_member(&org, &treasury_id, &user_id, &ctx.session.user.id)
            .await
            .map(|_| true)
    } else {
        pg.revoke_treasury_member(&org, &treasury_id, &user_id)
            .await
    }
    .map_err(|_| ApiError::dependency_unavailable(t.clone()))?;
    set_grant(&org, &treasury_id, &user_id, grant);
    Ok(json(
        StatusCode::OK,
        serde_json::json!({"userId": user_id, "role": if grant {"AUDITOR"} else {"NONE"}, "changed": ok}),
    ))
}

pub async fn put_member(
    State(state): State<AppState>,
    Path((treasury_id, user_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    member_write(state, treasury_id, user_id, req, true).await
}

pub async fn delete_member(
    State(state): State<AppState>,
    Path((treasury_id, user_id)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    member_write(state, treasury_id, user_id, req, false).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORG_A: &str = "00000000-0000-4000-8000-0000000000a1";
    const ORG_B: &str = "00000000-0000-4000-8000-0000000000b1";

    #[test]
    fn gov_10_foreign_org_object_is_not_found() {
        for role in [Role::Admin, Role::Operator, Role::Auditor] {
            assert_eq!(
                authorize(ORG_A, Some(ORG_B), &role, None, Permission::Member),
                Err(Denial::NotFound)
            );
            assert_eq!(
                authorize(ORG_A, None, &role, None, Permission::Member),
                Err(Denial::NotFound)
            );
        }
        assert_eq!(
            authorize(
                ORG_A,
                Some(ORG_A),
                &Role::Operator,
                None,
                Permission::Signer
            ),
            Ok(())
        );
    }

    #[test]
    fn gov_10_viewer_grant_never_inherits_signer_powers() {
        let g = Role::Auditor;
        for org in [Role::Admin, Role::Operator] {
            for p in [
                Permission::Signer,
                Permission::HumanWrite,
                Permission::Admin,
                Permission::Proposer,
                Permission::Beneficiary,
            ] {
                assert_eq!(
                    authorize(ORG_A, Some(ORG_A), &org, Some(&g), p),
                    Err(Denial::Forbidden),
                    "{org:?} narrowed must not hold {p:?}"
                );
            }
            assert_eq!(
                authorize(
                    ORG_A,
                    Some(ORG_A),
                    &org,
                    Some(&g),
                    Permission::HumanAuditExport
                ),
                Ok(())
            );
        }
        // negative control: without the grant the same org role does sign.
        assert_eq!(
            authorize(
                ORG_A,
                Some(ORG_A),
                &Role::Operator,
                None,
                Permission::Signer
            ),
            Ok(())
        );
    }

    #[test]
    fn gov_10_grant_cannot_widen_or_apply_to_non_members() {
        assert!(!within_ceiling(&Role::Developer, &Role::Auditor));
        assert!(!within_ceiling(&Role::Agent, &Role::Auditor));
        assert!(!within_ceiling(&Role::Public, &Role::Auditor));
        for wider in [
            Role::Admin,
            Role::Operator,
            Role::Developer,
            Role::Agent,
            Role::Public,
        ] {
            assert!(!grantable(&wider));
            assert_eq!(
                effective_role(&Role::Admin, Some(&wider)),
                Err(Denial::Forbidden)
            );
        }
        assert_eq!(effective_role(&Role::Operator, None), Ok(Role::Operator));
        assert_eq!(
            effective_role(&Role::Operator, Some(&Role::Auditor)),
            Ok(Role::Auditor)
        );
    }

    #[test]
    fn gov_10_grant_cache_scopes_by_org_treasury_user() {
        set_grant(ORG_A, "t1", "u1", true);
        assert!(has_grant(ORG_A, "t1", "u1"));
        assert!(!has_grant(ORG_B, "t1", "u1"));
        assert!(!has_grant(ORG_A, "t2", "u1"));
        set_grant(ORG_A, "t1", "u1", false);
        assert!(!has_grant(ORG_A, "t1", "u1"));
    }
}
