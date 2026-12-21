//! R4 organization-scoped suppliers, immutable payee versions, destination-control verification and
//! private PDF attachments (A63, B2B-01..03). Payee state here never creates spend authority: a detached
//! control proof only marks a payee VERIFIED; payments still need their own policy and approval path.
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Arc, Mutex as StdMutex, OnceLock, Weak},
};

use axum::{
    body::Body,
    extract::Request,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use orbitra_rail_common::{
    Challenge, CreateSupplierInput, ErrorCode, File, Mode, NetworkId, Payee, PayeeChallengeInput,
    PayeeState, ProofKind, RevisePayeeInput, Role, Supplier, SupplierStatus, VerifyPayeeInput,
};
use serde::Serialize;
use tokio::sync::Mutex;

use crate::auth::{
    apply_private_headers, base64_decode, base64_encode, ct_eq, extract_idempotency_key,
    format_utc_rfc3339, hex_lower, is_valid_evm_address, is_valid_stellar_strkey, is_valid_uuid_v4,
    json_cached_response, parse_json_body, read_body_up_to, role_permits, sha256, verify_csrf,
    verify_origin, verify_session, ApiError, AuthState, Permission,
};
use crate::treasury::{
    api_error, append_audit, auth_mutation, auth_read_fresh, check_treasury_exists,
    derive_scoped_hash, lookup_idem, save_idem, serialize_json_str, state_conflict, BackendState,
};

pub const MAX_ATTACHMENT_BYTES: usize = 5 * 1024 * 1024;
pub const PAYEE_CHALLENGE_TTL_SECS: u64 = 300;
const STELLAR_USDC: &str =
    "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
const SEPOLIA_USDC: &str = "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";
const VERIFY_METHOD: &str = "WALLET_SIGNATURE";
// Active-content markers a payables PDF has no business carrying.
const PDF_DENY_TOKENS: [&[u8]; 5] = [
    b"/JavaScript",
    b"/JS",
    b"/Launch",
    b"/EmbeddedFile",
    b"/OpenAction",
];

#[derive(Clone, Debug)]
pub struct SupplierRec {
    pub supplier: Supplier,
    pub org_id: String,
    pub created_by: String,
}

#[derive(Clone, Debug)]
pub struct PayeeRec {
    pub payee: Payee,
    pub org_id: String,
    pub treasury_id: String,
    pub created_by: String,
    pub proof_digest: Option<String>,
    pub reviewer: Option<String>,
    pub method: Option<String>,
    pub verified_at: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ChallengeRec {
    pub id: String,
    pub org_id: String,
    pub payee_id: String,
    pub revision: u32,
    pub nonce: String,
    pub address: String,
    pub payload_b64: String,
    pub request_id: String,
    pub issued_by: String,
    pub expires_at: u64,
    pub consumed_at: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct FileRec {
    pub id: String,
    pub org_id: String,
    pub treasury_id: String,
    pub storage_key: String,
    pub digest: String,
    pub owner_id: String,
    pub bytes: usize,
    pub created_at: String,
    /// Kept in memory only when no database is attached; otherwise read back from orb_file.
    pub content: Option<Vec<u8>>,
}

#[derive(Default)]
pub struct SupplierState {
    pub suppliers: BTreeMap<String, SupplierRec>,
    pub payees: BTreeMap<String, PayeeRec>,
    pub challenges: BTreeMap<String, ChallengeRec>,
    pub files: BTreeMap<String, FileRec>,
    pub loaded_orgs: BTreeSet<String>,
}

/// Rows changed by one operation; persisted in one database transaction before memory changes.
#[derive(Default)]
pub struct Delta {
    pub suppliers: Vec<SupplierRec>,
    pub payees: Vec<PayeeRec>,
    pub challenges: Vec<ChallengeRec>,
    pub files: Vec<(FileRec, Vec<u8>)>,
}

pub type SupplierStore = Arc<Mutex<SupplierState>>;

type Registry = StdMutex<
    HashMap<
        usize,
        (
            Weak<std::sync::RwLock<crate::treasury::BackendStore>>,
            SupplierStore,
        ),
    >,
>;

/// BackendState is defined outside this module; its shared store Arc identifies one backend instance.
pub fn supplier_store(backend: &BackendState) -> SupplierStore {
    static REG: OnceLock<Registry> = OnceLock::new();
    let reg = REG.get_or_init(|| StdMutex::new(HashMap::new()));
    let key = Arc::as_ptr(&backend.store) as usize;
    let mut map = reg.lock().unwrap_or_else(|e| e.into_inner());
    map.retain(|_, (w, _)| w.strong_count() > 0);
    let entry = map
        .entry(key)
        .or_insert_with(|| (Arc::downgrade(&backend.store), Arc::default()));
    entry.1.clone()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Verification {
    method: String,
    reviewer_id: String,
    verified_at: String,
}

#[derive(Serialize)]
struct PayeeView {
    #[serde(flatten)]
    payee: Payee,
    verification: Option<Verification>,
}

impl PayeeView {
    fn of(r: &PayeeRec) -> Self {
        let verification = match (&r.method, &r.reviewer, &r.verified_at) {
            (Some(m), Some(rv), Some(at)) => Some(Verification {
                method: m.clone(),
                reviewer_id: rv.clone(),
                verified_at: at.clone(),
            }),
            _ => None,
        };
        Self {
            payee: r.payee.clone(),
            verification,
        }
    }
}

fn approved_pair(network: &NetworkId, asset: &str) -> bool {
    matches!(
        (network, asset),
        (NetworkId::StellarTestnet, STELLAR_USDC) | (NetworkId::Eip15511155111, SEPOLIA_USDC)
    )
}

fn unprocessable(code: ErrorCode, msg: &str, next: &str, trace_id: &str) -> ApiError {
    api_error(
        StatusCode::UNPROCESSABLE_ENTITY,
        code,
        msg,
        next,
        trace_id.to_owned(),
    )
}

/// Payee a payment may be approved against: supplier VERIFIED and this exact payee the VERIFIED one.
/// Superseded, suspended, unverified or foreign-supplier payees fail with PAYEE_STALE.
pub fn check_payee_approvable(
    st: &SupplierState,
    org_id: &str,
    payee_id: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    let p = st
        .payees
        .get(payee_id)
        .filter(|p| p.org_id == org_id)
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    let supplier_ok = st
        .suppliers
        .get(&p.payee.supplier_id)
        .is_some_and(|s| s.supplier.status == SupplierStatus::Verified);
    if supplier_ok && p.payee.state == PayeeState::Verified {
        Ok(())
    } else {
        Err(ApiError::payee_stale(trace_id))
    }
}

async fn ensure_loaded(
    backend: &BackendState,
    st: &mut SupplierState,
    org_id: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    if st.loaded_orgs.contains(org_id) {
        return Ok(());
    }
    if let Some(pg) = &backend.pg {
        let d = pg
            .load_supplier_state(org_id)
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
        apply(st, d);
    }
    st.loaded_orgs.insert(org_id.to_owned());
    Ok(())
}

fn apply(st: &mut SupplierState, d: Delta) {
    for s in d.suppliers {
        st.suppliers.insert(s.supplier.id.clone(), s);
    }
    for p in d.payees {
        st.payees.insert(p.payee.id.clone(), p);
    }
    for c in d.challenges {
        st.challenges.insert(c.id.clone(), c);
    }
    for (mut f, bytes) in d.files {
        f.content = (!bytes.is_empty()).then_some(bytes);
        st.files.insert(f.id.clone(), f);
    }
}

/// Persist first; only a durable write is allowed to change memory (never a half-applied state).
async fn commit(
    backend: &BackendState,
    st: &mut SupplierState,
    org_id: &str,
    mut d: Delta,
    trace_id: &str,
) -> Result<(), ApiError> {
    if let Some(pg) = &backend.pg {
        pg.persist_supplier_delta(org_id, &d)
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
        // The body now lives in orb_file; memory keeps metadata only.
        for (_, bytes) in d.files.iter_mut() {
            bytes.clear();
        }
        apply(st, d);
    } else {
        apply(st, d);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn audit(
    backend: &BackendState,
    auth: &AuthState,
    org_id: &str,
    treasury_id: &str,
    actor: &str,
    kind: &str,
    object_id: &str,
    trace_id: &str,
) {
    let evidence = derive_scoped_hash(b"ORBITRA/SUPPLIER_EVIDENCE/1", &[kind, object_id]);
    let mut s = backend.store.write().expect("backend write lock");
    let _ = append_audit(
        &mut s,
        org_id,
        treasury_id,
        actor,
        kind,
        &evidence,
        trace_id,
        &format_utc_rfc3339(auth.now_secs()),
    );
}

async fn serialize_json_str_owned<T: Serialize>(val: &T) -> String {
    serde_json::to_string(val).unwrap_or_default()
}

// ---- suppliers ----

pub async fn list_suppliers(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    offset: usize,
    limit: usize,
    headers: &HeaderMap,
    trace_id: &str,
) -> Result<(Vec<Supplier>, bool), ApiError> {
    let session = auth_read_fresh(
        auth,
        backend,
        headers,
        Permission::HumanAuditExport,
        false,
        trace_id,
    )
    .await?;
    let org = session.user.org_id;
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, &org, trace_id).await?;
    let mut all: Vec<Supplier> = st
        .suppliers
        .values()
        .filter(|s| s.org_id == org && s.supplier.treasury_id == treasury_id)
        .map(|s| s.supplier.clone())
        .collect();
    // Stable order so offset cursors never skip or repeat rows.
    all.sort_by(|a, b| (a.name.to_lowercase(), &a.id).cmp(&(b.name.to_lowercase(), &b.id)));
    let more = all.len() > offset + limit;
    Ok((all.into_iter().skip(offset).take(limit).collect(), more))
}

pub async fn create_supplier(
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
    let org = ctx.session.user.org_id.clone();
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    let body: CreateSupplierInput =
        parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "createSupplier", trace_id)? {
        return Ok(cached);
    }
    let name = body.name.trim().to_owned();
    if name.is_empty()
        || name.chars().count() > 120
        || name.chars().any(|c| c.is_control())
        || !is_valid_uuid_v4(&body.owner_id)
        || !auth
            .list_org_users(&org)
            .iter()
            .any(|u| u.id == body.owner_id)
    {
        return Err(ApiError::invalid_request(trace_id));
    }
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, &org, trace_id).await?;
    let lower = name.to_lowercase();
    if st.suppliers.values().any(|s| {
        s.org_id == org
            && s.supplier.treasury_id == treasury_id
            && s.supplier.name.to_lowercase() == lower
    }) {
        return Err(state_conflict(trace_id));
    }
    let rec = SupplierRec {
        supplier: Supplier {
            id: auth.new_uuid(),
            treasury_id: treasury_id.to_owned(),
            name,
            owner_id: body.owner_id,
            status: SupplierStatus::Proposed,
            revision: 1,
        },
        org_id: org.clone(),
        created_by: ctx.session.user.id.clone(),
    };
    let out = rec.supplier.clone();
    commit(
        backend,
        &mut st,
        &org,
        Delta {
            suppliers: vec![rec],
            ..Delta::default()
        },
        trace_id,
    )
    .await?;
    audit(
        backend,
        auth,
        &org,
        treasury_id,
        &ctx.session.user.id,
        "SUPPLIER_CREATED",
        &out.id,
        trace_id,
    );
    drop(st);
    let json = serialize_json_str(&out, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "createSupplier",
        StatusCode::CREATED,
        json.clone(),
    );
    Ok(json_cached_response(StatusCode::CREATED, json))
}

/// Administrative hold (investigator action): blocks every payee of the supplier from approval.
/// Not routed over HTTP in A63; exposed for the owning journey packets and tests.
pub async fn set_supplier_status(
    backend: &BackendState,
    org_id: &str,
    supplier_id: &str,
    status: SupplierStatus,
    trace_id: &str,
) -> Result<(), ApiError> {
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, org_id, trace_id).await?;
    let mut rec = st
        .suppliers
        .get(supplier_id)
        .filter(|s| s.org_id == org_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    rec.supplier.status = status;
    rec.supplier.revision += 1;
    commit(
        backend,
        &mut st,
        org_id,
        Delta {
            suppliers: vec![rec],
            ..Delta::default()
        },
        trace_id,
    )
    .await
}

// ---- payees ----

#[allow(clippy::too_many_arguments)]
pub async fn list_payees(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    supplier_id: &str,
    offset: usize,
    limit: usize,
    headers: &HeaderMap,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session = auth_read_fresh(
        auth,
        backend,
        headers,
        Permission::HumanAuditExport,
        false,
        trace_id,
    )
    .await?;
    let org = session.user.org_id;
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    if !is_valid_uuid_v4(supplier_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, &org, trace_id).await?;
    st.suppliers
        .get(supplier_id)
        .filter(|s| s.org_id == org && s.supplier.treasury_id == treasury_id)
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    let mut recs: Vec<&PayeeRec> = st
        .payees
        .values()
        .filter(|p| p.org_id == org && p.payee.supplier_id == supplier_id)
        .collect();
    recs.sort_by_key(|p| p.payee.version);
    let all: Vec<PayeeView> = recs.into_iter().map(PayeeView::of).collect();
    let more = all.len() > offset + limit;
    let items: Vec<PayeeView> = all.into_iter().skip(offset).take(limit).collect();
    drop(st);
    let items_json = serialize_json_str_owned(&items).await;
    page_envelope(&items_json, more, offset + limit)
}

fn page_envelope(items_json: &str, more: bool, next_offset: usize) -> Result<Response, ApiError> {
    let next = if more {
        format!(
            "\"{}\"",
            crate::auth::base64url_encode(format!("v1:payees:{next_offset}").as_bytes())
        )
    } else {
        "\"END\"".to_owned()
    };
    let mut resp = (
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )],
        format!(r#"{{"items":{items_json},"next":{next}}}"#),
    )
        .into_response();
    apply_private_headers(resp.headers_mut());
    Ok(resp)
}

pub async fn revise_payee(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    supplier_id: &str,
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
    let org = ctx.session.user.org_id.clone();
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    if !is_valid_uuid_v4(supplier_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let body: RevisePayeeInput = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "revisePayee", trace_id)? {
        return Ok(cached);
    }
    // Only an account address can sign a control proof: Stellar contract (C...) payees are refused.
    let address_ok = match body.network {
        NetworkId::StellarTestnet => is_valid_stellar_strkey(&body.address, 'G'),
        NetworkId::Eip15511155111 => is_valid_evm_address(&body.address),
    };
    if !address_ok {
        return Err(unprocessable(
            ErrorCode::BeneficiaryFormatInvalid,
            "The destination address cannot prove control.",
            "Use an account address on the selected network.",
            trace_id,
        ));
    }
    if !approved_pair(&body.network, &body.asset) {
        return Err(unprocessable(
            ErrorCode::UnsupportedRoute,
            "This asset is not approved on that network.",
            "Choose the USDC asset of the destination network.",
            trace_id,
        ));
    }
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, &org, trace_id).await?;
    let mut sup = st
        .suppliers
        .get(supplier_id)
        .filter(|s| s.org_id == org && s.supplier.treasury_id == treasury_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    if sup.supplier.status == SupplierStatus::Suspended {
        return Err(state_conflict(trace_id));
    }
    if body.revision != sup.supplier.revision {
        return Err(ApiError::payee_stale(trace_id));
    }
    let version = st
        .payees
        .values()
        .filter(|p| p.payee.supplier_id == supplier_id)
        .map(|p| p.payee.version)
        .max()
        .unwrap_or(0)
        + 1;
    // Every live payee of the same network+asset is superseded in this same commit, so
    // approvals bound to it can no longer pass check_payee_approvable.
    let mut changed: Vec<PayeeRec> = Vec::new();
    for p in st.payees.values().filter(|p| {
        p.payee.supplier_id == supplier_id
            && p.payee.network == body.network
            && p.payee.asset == body.asset
            && matches!(p.payee.state, PayeeState::Proposed | PayeeState::Verified)
    }) {
        let mut q = p.clone();
        q.payee.state = PayeeState::Superseded;
        changed.push(q);
    }
    let superseded: Vec<String> = changed.iter().map(|p| p.payee.id.clone()).collect();
    let new = PayeeRec {
        payee: Payee {
            id: auth.new_uuid(),
            supplier_id: supplier_id.to_owned(),
            version,
            network: body.network,
            asset: body.asset,
            address: body.address,
            state: PayeeState::Proposed,
        },
        org_id: org.clone(),
        treasury_id: treasury_id.to_owned(),
        created_by: ctx.session.user.id.clone(),
        proof_digest: None,
        reviewer: None,
        method: None,
        verified_at: None,
    };
    sup.supplier.revision += 1;
    let view = PayeeView::of(&new);
    let new_id = new.payee.id.clone();
    changed.push(new);
    commit(
        backend,
        &mut st,
        &org,
        Delta {
            suppliers: vec![sup],
            payees: changed,
            ..Delta::default()
        },
        trace_id,
    )
    .await?;
    let actor = ctx.session.user.id.clone();
    for id in &superseded {
        audit(
            backend,
            auth,
            &org,
            treasury_id,
            &actor,
            "PAYEE_SUPERSEDED",
            id,
            trace_id,
        );
    }
    audit(
        backend,
        auth,
        &org,
        treasury_id,
        &actor,
        "PAYEE_REVISED",
        &new_id,
        trace_id,
    );
    drop(st);
    let json = serialize_json_str(&view, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "revisePayee",
        StatusCode::CREATED,
        json.clone(),
    );
    Ok(json_cached_response(StatusCode::CREATED, json))
}

/// Shared by challenge and verify: payee must be the live PROPOSED one at the stated revision and the
/// reviewer must be independent of the maker and the supplier owner.
fn review_gate(
    st: &SupplierState,
    org: &str,
    treasury_id: &str,
    payee_id: &str,
    revision: u32,
    reviewer: &str,
    trace_id: &str,
) -> Result<(PayeeRec, SupplierRec), ApiError> {
    if !is_valid_uuid_v4(payee_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let p = st
        .payees
        .get(payee_id)
        .filter(|p| p.org_id == org && p.treasury_id == treasury_id)
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    let s = st
        .suppliers
        .get(&p.payee.supplier_id)
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    if p.payee.state == PayeeState::Superseded || revision != s.supplier.revision {
        return Err(ApiError::payee_stale(trace_id));
    }
    if p.payee.state != PayeeState::Proposed || s.supplier.status == SupplierStatus::Suspended {
        return Err(state_conflict(trace_id));
    }
    if reviewer == p.created_by || reviewer == s.supplier.owner_id || reviewer == s.created_by {
        return Err(ApiError::duty_conflict(trace_id));
    }
    Ok((p.clone(), s.clone()))
}

pub async fn payee_challenge(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    payee_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Reviewer,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let org = ctx.session.user.org_id.clone();
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    let body: PayeeChallengeInput =
        parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "payeeChallenge", trace_id)? {
        return Ok(cached);
    }
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, &org, trace_id).await?;
    let (p, _) = review_gate(
        &st,
        &org,
        treasury_id,
        payee_id,
        body.revision,
        &ctx.session.user.id,
        trace_id,
    )?;
    let now = auth.now_secs();
    let expires = now + PAYEE_CHALLENGE_TTL_SECS;
    let nonce_raw = auth.random_32();
    let nonce = hex_lower(&nonce_raw);
    let request_id = format!("PAYEE_CONTROL:{org}:{payee_id}:{}", body.revision);
    let payload_bytes: Vec<u8> = match p.payee.network {
        NetworkId::Eip15511155111 => crate::identity_r3::format_siwe_message(
            &crate::identity_r3::SiweMessageParams {
                domain: auth.origin_domain(),
                address: &p.payee.address,
                statement: "Prove control of this supplier payout destination for Orbitra.",
                uri: &auth.allowed_origin,
                chain_id: crate::identity_r3::SEPOLIA_CHAIN_ID,
                nonce: &nonce,
                issued_at: now,
                expires_at: expires,
                request_id: &request_id,
            },
        )
        .map_err(|_| ApiError::invalid_request(trace_id))?
        .into_bytes(),
        NetworkId::StellarTestnet => format!(
            "ORBITRA/PAYEE_CONTROL/1\norigin:{}\norg:{org}\ntreasury:{treasury_id}\npayee:{payee_id}\nrevision:{}\nnetwork:stellar:testnet\naddress:{}\nnonce:{nonce}\nexpires:{}",
            auth.allowed_origin,
            body.revision,
            p.payee.address,
            format_utc_rfc3339(expires)
        )
        .into_bytes(),
    };
    let rec = ChallengeRec {
        id: auth.new_uuid(),
        org_id: org.clone(),
        payee_id: payee_id.to_owned(),
        revision: body.revision,
        nonce: format!("0x{nonce}"),
        address: p.payee.address.clone(),
        payload_b64: base64_encode(&payload_bytes),
        request_id,
        issued_by: ctx.session.user.id.clone(),
        expires_at: expires,
        consumed_at: None,
    };
    let out = Challenge {
        id: rec.id.clone(),
        payload: rec.payload_b64.clone(),
        expires_at: format_utc_rfc3339(expires),
    };
    let cid = rec.id.clone();
    commit(
        backend,
        &mut st,
        &org,
        Delta {
            challenges: vec![rec],
            ..Delta::default()
        },
        trace_id,
    )
    .await?;
    audit(
        backend,
        auth,
        &org,
        treasury_id,
        &ctx.session.user.id,
        "PAYEE_CHALLENGE_ISSUED",
        &cid,
        trace_id,
    );
    drop(st);
    let json = serialize_json_str(&out, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "payeeChallenge",
        StatusCode::OK,
        json.clone(),
    );
    Ok(json_cached_response(StatusCode::OK, json))
}

fn verify_control_signature(
    auth: &AuthState,
    p: &PayeeRec,
    ch: &ChallengeRec,
    signature: &str,
    now: u64,
) -> bool {
    match p.payee.network {
        NetworkId::Eip15511155111 => auth
            .verify_link_proof(
                ProofKind::Siwe,
                &ch.payload_b64,
                &ch.address,
                auth.origin_domain(),
                &auth.allowed_origin,
                ch.nonce.trim_start_matches("0x"),
                &ch.request_id,
                None,
                signature,
                now,
            )
            .is_ok(),
        NetworkId::StellarTestnet => {
            let (Some(sig), Some(msg)) = (base64_decode(signature), base64_decode(&ch.payload_b64))
            else {
                return false;
            };
            if auth.mode == Mode::Local
                && ct_eq(
                    &sig,
                    &sha256(
                        format!("ORBITRA-LOCAL-PROOF-V1:{}:{}", ch.address, ch.payload_b64)
                            .as_bytes(),
                    ),
                )
            {
                return true;
            }
            let Ok(pk) = stellar_strkey::ed25519::PublicKey::from_string(&ch.address) else {
                return false;
            };
            let (Ok(vk), Ok(sig)) = (VerifyingKey::from_bytes(&pk.0), Signature::from_slice(&sig))
            else {
                return false;
            };
            vk.verify(&msg, &sig).is_ok()
        }
    }
}

pub async fn verify_payee(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    payee_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Reviewer,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let org = ctx.session.user.org_id.clone();
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    let body: VerifyPayeeInput = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "verifyPayee", trace_id)? {
        return Ok(cached);
    }
    if body.nonce.len() != 66 || body.signature.is_empty() || body.signature.len() > 4096 {
        return Err(ApiError::invalid_request(trace_id));
    }
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, &org, trace_id).await?;
    let reviewer = ctx.session.user.id.clone();
    let (p, mut sup) = review_gate(
        &st,
        &org,
        treasury_id,
        payee_id,
        body.revision,
        &reviewer,
        trace_id,
    )?;
    let now = auth.now_secs();
    let mut ch = st
        .challenges
        .values()
        .find(|c| c.org_id == org && c.payee_id == payee_id && c.nonce == body.nonce)
        .cloned()
        .ok_or_else(|| ApiError::invalid_proof(trace_id))?;
    if ch.consumed_at.is_some() || now > ch.expires_at || ch.revision != body.revision {
        return Err(ApiError::invalid_proof(trace_id));
    }
    if !verify_control_signature(auth, &p, &ch, &body.signature, now) {
        return Err(ApiError::invalid_proof(trace_id));
    }
    let proof_digest = {
        let mut m = b"ORBITRA/PAYEE_PROOF/1\0".to_vec();
        m.extend_from_slice(ch.payload_b64.as_bytes());
        m.push(0);
        m.extend_from_slice(body.signature.trim().as_bytes());
        format!("0x{}", hex_lower(&sha256(&m)))
    };
    if st
        .payees
        .values()
        .any(|q| q.proof_digest.as_deref() == Some(proof_digest.as_str()))
    {
        return Err(ApiError::invalid_proof(trace_id));
    }
    ch.consumed_at = Some(now);
    let mut np = p.clone();
    np.payee.state = PayeeState::Verified;
    np.proof_digest = Some(proof_digest);
    np.reviewer = Some(reviewer.clone());
    np.method = Some(VERIFY_METHOD.to_owned());
    np.verified_at = Some(format_utc_rfc3339(now));
    sup.supplier.status = SupplierStatus::Verified;
    let view = PayeeView::of(&np);
    commit(
        backend,
        &mut st,
        &org,
        Delta {
            suppliers: vec![sup],
            payees: vec![np],
            challenges: vec![ch],
            ..Delta::default()
        },
        trace_id,
    )
    .await?;
    audit(
        backend,
        auth,
        &org,
        treasury_id,
        &reviewer,
        "PAYEE_VERIFIED",
        payee_id,
        trace_id,
    );
    drop(st);
    let json = serialize_json_str(&view, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "verifyPayee",
        StatusCode::OK,
        json.clone(),
    );
    Ok(json_cached_response(StatusCode::OK, json))
}

// ---- attachments ----

fn is_safe_pdf(b: &[u8]) -> bool {
    let tail = &b[b.len().saturating_sub(1024)..];
    b.starts_with(b"%PDF-")
        && tail.windows(5).any(|w| w == b"%%EOF")
        && !PDF_DENY_TOKENS
            .iter()
            .any(|t| b.windows(t.len()).any(|w| w == *t))
}

pub async fn upload_attachment(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let headers = req.headers().clone();
    verify_origin(auth, &headers, trace_id)?;
    let session = verify_session(auth, &headers, trace_id)?;
    verify_csrf(&session, &headers, trace_id)?;
    extract_idempotency_key(&headers, trace_id)?;
    if !role_permits(&session.user.role, Permission::Admin) || session.user.role == Role::Agent {
        return Err(ApiError::forbidden(trace_id));
    }
    let org = session.user.org_id.clone();
    backend.maybe_refresh_org(auth, &org).await;
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    let is_pdf = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("application/pdf")
        });
    if !is_pdf {
        return Err(ApiError::invalid_request(trace_id));
    }
    let bytes = read_body_up_to(req, MAX_ATTACHMENT_BYTES, trace_id).await?;
    if bytes.is_empty() || !is_safe_pdf(&bytes) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let digest = format!("0x{}", hex_lower(&sha256(&bytes)));
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, &org, trace_id).await?;
    if let Some(existing) = st
        .files
        .values()
        .find(|f| f.org_id == org && f.treasury_id == treasury_id && f.digest == digest)
    {
        let out = File {
            id: existing.id.clone(),
            digest,
        };
        return Ok(crate::treasury::json_private_response(StatusCode::OK, &out));
    }
    let rec = FileRec {
        id: auth.new_uuid(),
        org_id: org.clone(),
        treasury_id: treasury_id.to_owned(),
        storage_key: hex_lower(&auth.random_32()),
        digest: digest.clone(),
        owner_id: session.user.id.clone(),
        bytes: bytes.len(),
        created_at: format_utc_rfc3339(auth.now_secs()),
        content: None,
    };
    let out = File {
        id: rec.id.clone(),
        digest,
    };
    commit(
        backend,
        &mut st,
        &org,
        Delta {
            files: vec![(rec, bytes.to_vec())],
            ..Delta::default()
        },
        trace_id,
    )
    .await?;
    audit(
        backend,
        auth,
        &org,
        treasury_id,
        &session.user.id,
        "ATTACHMENT_UPLOADED",
        &out.id,
        trace_id,
    );
    Ok(crate::treasury::json_private_response(
        StatusCode::CREATED,
        &out,
    ))
}

pub async fn download_attachment(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    attachment_id: &str,
    headers: &HeaderMap,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let session = auth_read_fresh(
        auth,
        backend,
        headers,
        Permission::HumanWrite,
        true,
        trace_id,
    )
    .await?;
    let org = session.user.org_id;
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    if !is_valid_uuid_v4(attachment_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, &org, trace_id).await?;
    let f = st
        .files
        .get(attachment_id)
        .filter(|f| f.org_id == org && f.treasury_id == treasury_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    drop(st);
    let content = match (&f.content, &backend.pg) {
        (Some(c), _) => c.clone(),
        (None, Some(pg)) => pg
            .load_file_content(&org, &f.id)
            .await
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?
            .ok_or_else(|| ApiError::not_found(trace_id))?,
        _ => return Err(ApiError::not_found(trace_id)),
    };
    if format!("0x{}", hex_lower(&sha256(&content))) != f.digest {
        return Err(ApiError::dependency_unavailable(trace_id));
    }
    audit(
        backend,
        auth,
        &org,
        treasury_id,
        &session.user.id,
        "ATTACHMENT_DOWNLOADED",
        &f.id,
        trace_id,
    );
    let mut resp = Response::new(Body::from(content));
    let h = resp.headers_mut();
    apply_private_headers(h);
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename=\"{}.pdf\"", f.id))
            .map_err(|_| ApiError::dependency_unavailable(trace_id))?,
    );
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );
    Ok(resp)
}
