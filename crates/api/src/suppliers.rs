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
    AttemptState, BindPlanInput, Challenge, CreateInvoiceInput, CreatePlanInput,
    CreateSupplierInput, DecideInvoiceInput, DecideInvoiceInputDecision, ErrorCode, File,
    ImportInvoicesInput, Invoice, InvoiceState, Leg, Mode, NetworkId, Payee, PayeeChallengeInput,
    PayeeState, Phase, Plan, PlanState, ProofKind, RevisePayeeInput, RevisionAck, Role, Status,
    Supplier, SupplierStatus, VerifyPayeeInput,
};
use serde::{Deserialize, Serialize};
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
    ZERO_HASH,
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
    pub invoices: BTreeMap<String, InvoiceRec>,
    pub allocations: BTreeMap<String, AllocRec>,
    /// shortcut: plans are in memory only (DRAFT is cheap to recreate); bindPlan persists the allocations.
    /// Upgrade with an orb_plan table when plans must survive a restart.
    pub plans: BTreeMap<String, PlanRec>,
    /// Append-only finance decisions in decision order (index = export sequence).
    pub decisions: Vec<DecisionRec>,
    pub loaded_orgs: BTreeSet<String>,
}

/// Rows changed by one operation; persisted in one database transaction before memory changes.
#[derive(Default)]
pub struct Delta {
    pub suppliers: Vec<SupplierRec>,
    pub payees: Vec<PayeeRec>,
    pub challenges: Vec<ChallengeRec>,
    pub files: Vec<(FileRec, Vec<u8>)>,
    pub invoices: Vec<InvoiceRec>,
    pub allocations: Vec<AllocRec>,
    pub decisions: Vec<DecisionRec>,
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
    for i in d.invoices {
        st.invoices.insert(i.invoice.id.clone(), i);
    }
    for a in d.allocations {
        st.allocations.insert(a.id.clone(), a);
    }
    for x in d.decisions {
        if !st.decisions.iter().any(|y| y.id == x.id) {
            st.decisions.push(x);
        }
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
            if local_proof_allowed(auth)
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

/// The deterministic local proof is a test/dev stand-in: honoured only in LOCAL mode on a loopback origin,
/// so a misconfigured deployment (public origin) fails closed to real signatures.
pub(crate) fn local_proof_allowed(auth: &AuthState) -> bool {
    let host = auth.origin_domain();
    let host = host.rsplit_once(':').map_or(host, |(h, _)| h);
    auth.mode == Mode::Local && matches!(host, "localhost" | "127.0.0.1" | "[::1]")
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

// ---- obligations (A64, B2B-04/05) ----
// An obligation never moves money. It records what is owed and how much of it is held by an in-progress
// payment allocation. Spend authority still comes only from policy, approval and the intent workflow.

pub const MAX_IMPORT_ROWS: usize = 500;

#[derive(Clone, Debug)]
pub struct InvoiceRec {
    pub invoice: Invoice,
    pub org_id: String,
    pub treasury_id: String,
    pub dedupe_key: String,
    pub attachment_id: String,
    pub attachment_digest: String,
    pub created_by: String,
    pub seq: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AllocState {
    Held,
    Accepted,
    Released,
}

impl AllocState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Held => "HELD",
            Self::Accepted => "ACCEPTED",
            Self::Released => "RELEASED",
        }
    }
    pub fn from_db(s: &str) -> Result<Self, String> {
        match s {
            "HELD" => Ok(Self::Held),
            "ACCEPTED" => Ok(Self::Accepted),
            "RELEASED" => Ok(Self::Released),
            o => Err(format!("allocation state '{o}'")),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AllocRec {
    pub id: String,
    pub org_id: String,
    pub treasury_id: String,
    pub invoice_id: String,
    pub payee_id: String,
    pub fact_id: String,
    pub leg_id: String,
    pub amount: u128,
    pub accepted: Option<u128>,
    pub state: AllocState,
    pub created_by: String,
}

/// One finance decision, kept forever. `prior_revision` is the invoice revision it was taken against.
#[derive(Clone, Debug)]
pub struct DecisionRec {
    pub id: String,
    pub org_id: String,
    pub treasury_id: String,
    pub invoice_id: String,
    pub leg_id: String,
    pub fact_id: String,
    pub actor_id: String,
    pub decision: &'static str,
    pub amount: u128,
    pub reason: String,
    pub prior_revision: u32,
}

enum Placed {
    Created(InvoiceRec),
    Duplicate(InvoiceRec),
}

fn is_hash(s: &str) -> bool {
    s.len() == 66
        && s.starts_with("0x")
        && s[2..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// "INV-1042", "inv 1042" and "INV1042" are the same payable.
fn dedupe_key(number: &str) -> Option<String> {
    let t = number.trim();
    if t.is_empty() || t.len() > 64 || !t.chars().all(|c| c.is_ascii_graphic() || c == ' ') {
        return None;
    }
    let k: String = t
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    (!k.is_empty()).then_some(k)
}

#[allow(clippy::too_many_arguments)]
fn place_row(
    st: &SupplierState,
    pending: &[InvoiceRec],
    org: &str,
    treasury_id: &str,
    user: &str,
    new_id: impl FnOnce() -> String,
    row: &CreateInvoiceInput,
) -> Result<Placed, &'static str> {
    let key = dedupe_key(&row.invoice_number).ok_or("INVALID_NUMBER")?;
    let scale = match row.asset.as_str() {
        STELLAR_USDC => 7,
        SEPOLIA_USDC => 6,
        _ => return Err("UNSUPPORTED_ASSET"),
    };
    if row.scale != scale {
        return Err("INVALID_SCALE");
    }
    if crate::treasury::parse_canonical_amount(&row.amount).map_or(true, |v| v == 0) {
        return Err("INVALID_AMOUNT");
    }
    let due =
        crate::treasury::parse_rfc3339_utc_seconds(&row.due_at).map_err(|_| "INVALID_DUE_DATE")?;
    let due_at = format_utc_rfc3339(due);
    if !is_hash(&row.attachment_digest) {
        return Err("INVALID_DIGEST");
    }
    let sup = st
        .suppliers
        .get(&row.supplier_id)
        .filter(|s| s.org_id == org && s.supplier.treasury_id == treasury_id)
        .ok_or("SUPPLIER_NOT_FOUND")?;
    if sup.supplier.status == SupplierStatus::Suspended {
        return Err("SUPPLIER_SUSPENDED");
    }
    // The file must exist in this organization and treasury and hash to the digest the caller binds.
    let file = st
        .files
        .get(&row.attachment_id)
        .filter(|f| f.org_id == org && f.treasury_id == treasury_id)
        .ok_or("ATTACHMENT_NOT_FOUND")?;
    if file.digest != row.attachment_digest {
        return Err("ATTACHMENT_DIGEST_MISMATCH");
    }
    if let Some(e) = st.invoices.values().chain(pending.iter()).find(|i| {
        i.org_id == org
            && i.treasury_id == treasury_id
            && i.invoice.supplier_id == row.supplier_id
            && i.dedupe_key == key
    }) {
        let x = &e.invoice;
        return if x.asset == row.asset
            && x.amount == row.amount
            && x.due_at == due_at
            && e.attachment_digest == row.attachment_digest
        {
            Ok(Placed::Duplicate(e.clone()))
        } else {
            Err("DUPLICATE_CONFLICT")
        };
    }
    Ok(Placed::Created(InvoiceRec {
        invoice: Invoice {
            id: new_id(),
            supplier_id: row.supplier_id.clone(),
            invoice_number: row.invoice_number.trim().to_owned(),
            asset: row.asset.clone(),
            scale,
            amount: row.amount.clone(),
            due_at,
            outstanding: row.amount.clone(),
            state: InvoiceState::Open,
            revision: 1,
        },
        org_id: org.to_owned(),
        treasury_id: treasury_id.to_owned(),
        dedupe_key: key,
        attachment_id: row.attachment_id.clone(),
        attachment_digest: row.attachment_digest.clone(),
        created_by: user.to_owned(),
        seq: (st.invoices.len() + pending.len()) as u64,
    }))
}

/// The loaded supplier state of one organization, held locked. Used by b08 and c04; always take this
/// lock before opening their database transaction.
pub(crate) async fn lock_state(
    backend: &BackendState,
    org_id: &str,
    trace_id: &str,
) -> Result<tokio::sync::OwnedMutexGuard<SupplierState>, ApiError> {
    let mut st = supplier_store(backend).lock_owned().await;
    ensure_loaded(backend, &mut st, org_id, trace_id).await?;
    Ok(st)
}

/// Read-only placement of one row: the id of the identical stored obligation, or None when new.
pub(crate) fn preview_row(
    st: &SupplierState,
    org: &str,
    treasury_id: &str,
    row: &CreateInvoiceInput,
) -> Result<Option<String>, &'static str> {
    match place_row(st, &[], org, treasury_id, "", String::new, row)? {
        Placed::Created(_) => Ok(None),
        Placed::Duplicate(r) => Ok(Some(r.invoice.id)),
    }
}

/// Create obligations with the same rules as `create_invoice`, all in one commit. Each row names the
/// id to use. Returns the id each row resolved to; any refused row writes nothing.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn create_rows(
    auth: &AuthState,
    backend: &BackendState,
    st: &mut SupplierState,
    org: &str,
    treasury_id: &str,
    user: &str,
    rows: &[(String, CreateInvoiceInput)],
    trace_id: &str,
) -> Result<Vec<String>, ApiError> {
    let mut pending: Vec<InvoiceRec> = Vec::new();
    let mut ids = Vec::with_capacity(rows.len());
    for (id, row) in rows {
        let placed = place_row(st, &pending, org, treasury_id, user, || id.clone(), row)
            .map_err(|r| row_error(r, trace_id))?;
        match placed {
            Placed::Created(rec) => {
                ids.push(rec.invoice.id.clone());
                pending.push(rec);
            }
            Placed::Duplicate(rec) => ids.push(rec.invoice.id),
        }
    }
    let created: Vec<String> = pending.iter().map(|r| r.invoice.id.clone()).collect();
    if !pending.is_empty() {
        let d = Delta {
            invoices: pending,
            ..Delta::default()
        };
        commit(backend, st, org, d, trace_id).await?;
    }
    for id in created {
        audit(
            backend,
            auth,
            org,
            treasury_id,
            user,
            "INVOICE_CREATED",
            &id,
            trace_id,
        );
    }
    Ok(ids)
}

/// Release one held allocation. The caller has already proven from signing state that its payment
/// never left (b08::signing_stage).
pub(crate) async fn release_allocation(
    backend: &BackendState,
    st: &mut SupplierState,
    org: &str,
    allocation_id: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    let mut a = st
        .allocations
        .get(allocation_id)
        .filter(|a| a.org_id == org && a.state == AllocState::Held)
        .cloned()
        .ok_or_else(|| state_conflict(trace_id))?;
    let mut rec = st
        .invoices
        .get(&a.invoice_id)
        .filter(|i| i.org_id == org)
        .cloned()
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    let others_held = st
        .allocations
        .values()
        .any(|o| o.invoice_id == a.invoice_id && o.state == AllocState::Held && o.id != a.id);
    if !others_held
        && matches!(
            rec.invoice.state,
            InvoiceState::Reserved | InvoiceState::FinanceAcceptancePending
        )
    {
        rec.invoice.state = if rec.invoice.outstanding == rec.invoice.amount {
            InvoiceState::Open
        } else {
            InvoiceState::Partial
        };
    }
    rec.invoice.revision += 1;
    a.state = AllocState::Released;
    let d = Delta {
        invoices: vec![rec],
        allocations: vec![a],
        ..Delta::default()
    };
    commit(backend, st, org, d, trace_id).await
}

fn row_error(reason: &str, trace_id: &str) -> ApiError {
    match reason {
        "SUPPLIER_NOT_FOUND" | "ATTACHMENT_NOT_FOUND" => ApiError::not_found(trace_id),
        "DUPLICATE_CONFLICT" | "SUPPLIER_SUSPENDED" => state_conflict(trace_id),
        "INVALID_AMOUNT" => unprocessable(
            ErrorCode::InvalidAmount,
            "The amount is not valid.",
            "Use a positive whole number of atomic units.",
            trace_id,
        ),
        "UNSUPPORTED_ASSET" => unprocessable(
            ErrorCode::UnsupportedRoute,
            "The asset is not supported.",
            "Choose a supported asset.",
            trace_id,
        ),
        _ => ApiError::invalid_request(trace_id),
    }
}

pub async fn list_invoices(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    offset: usize,
    limit: usize,
    headers: &HeaderMap,
    trace_id: &str,
) -> Result<(Vec<Invoice>, bool), ApiError> {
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
    let mut recs: Vec<&InvoiceRec> = st
        .invoices
        .values()
        .filter(|i| i.org_id == org && i.treasury_id == treasury_id)
        .collect();
    recs.sort_by_key(|i| i.seq);
    let more = recs.len() > offset + limit;
    Ok((
        recs.into_iter()
            .skip(offset)
            .take(limit)
            .map(|i| i.invoice.clone())
            .collect(),
        more,
    ))
}

pub async fn create_invoice(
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
        Permission::HumanWrite,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let org = ctx.session.user.org_id.clone();
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    let body: CreateInvoiceInput = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "createInvoice", trace_id)? {
        return Ok(cached);
    }
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, &org, trace_id).await?;
    let placed = place_row(
        &st,
        &[],
        &org,
        treasury_id,
        &ctx.session.user.id,
        || auth.new_uuid(),
        &body,
    )
    .map_err(|r| row_error(r, trace_id))?;
    let (status, rec) = match placed {
        Placed::Duplicate(rec) => (StatusCode::OK, rec),
        Placed::Created(rec) => {
            commit(
                backend,
                &mut st,
                &org,
                Delta {
                    invoices: vec![rec.clone()],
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
                "INVOICE_CREATED",
                &rec.invoice.id,
                trace_id,
            );
            (StatusCode::CREATED, rec)
        }
    };
    drop(st);
    let json = serialize_json_str(&rec.invoice, trace_id).await?;
    save_idem(auth, backend, &ctx, "createInvoice", status, json.clone());
    Ok(json_cached_response(status, json))
}

pub async fn import_invoices(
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
        Permission::HumanWrite,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let org = ctx.session.user.org_id.clone();
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    let body: ImportInvoicesInput =
        parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if body.rows.is_empty() || body.rows.len() > MAX_IMPORT_ROWS {
        return Err(ApiError::invalid_request(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "importInvoices", trace_id)? {
        return Ok(cached);
    }
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, &org, trace_id).await?;
    let mut pending: Vec<InvoiceRec> = Vec::new();
    let mut results = Vec::with_capacity(body.rows.len());
    for (index, row) in body.rows.iter().enumerate() {
        let placed = place_row(
            &st,
            &pending,
            &org,
            treasury_id,
            &ctx.session.user.id,
            || auth.new_uuid(),
            row,
        );
        results.push(match placed {
            Ok(Placed::Created(rec)) => {
                let id = rec.invoice.id.clone();
                pending.push(rec);
                let reason = if body.dry_run { "WOULD_CREATE" } else { "CREATED" };
                serde_json::json!({"index": index, "reason": reason, "obligationId": id})
            }
            Ok(Placed::Duplicate(rec)) => {
                serde_json::json!({"index": index, "reason": "DUPLICATE", "obligationId": rec.invoice.id})
            }
            Err(reason) => serde_json::json!({"index": index, "reason": reason}),
        });
    }
    if !body.dry_run && !pending.is_empty() {
        let ids: Vec<String> = pending.iter().map(|r| r.invoice.id.clone()).collect();
        commit(
            backend,
            &mut st,
            &org,
            Delta {
                invoices: pending,
                ..Delta::default()
            },
            trace_id,
        )
        .await?;
        for id in ids {
            audit(
                backend,
                auth,
                &org,
                treasury_id,
                &ctx.session.user.id,
                "INVOICE_CREATED",
                &id,
                trace_id,
            );
        }
    }
    drop(st);
    let json = serialize_json_str(&results, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "importInvoices",
        StatusCode::OK,
        json.clone(),
    );
    Ok(json_cached_response(StatusCode::OK, json))
}

fn acceptance_pending(trace_id: &str) -> ApiError {
    api_error(
        StatusCode::CONFLICT,
        ErrorCode::AcceptancePending,
        "Finance has not accepted the earlier payment.",
        "Wait for finance to decide before allocating again.",
        trace_id.to_owned(),
    )
}

/// Convert atomic units between decimal scales. None on overflow or on dust the target cannot express.
fn scale_exact(amount: u128, from: u32, to: u32) -> Option<u128> {
    let factor = 10u128.checked_pow(from.abs_diff(to))?;
    if to >= from {
        amount.checked_mul(factor)
    } else {
        amount.is_multiple_of(factor).then(|| amount / factor)
    }
}

/// What a new payment may still take: the amount owed minus every amount already held for a leg. The
/// invoice's own `outstanding` counts accepted payments only.
fn unheld(st: &SupplierState, invoice: &Invoice) -> u128 {
    let held: u128 = st
        .allocations
        .values()
        .filter(|a| a.invoice_id == invoice.id && a.state == AllocState::Held)
        .map(|a| a.amount)
        .sum();
    invoice
        .outstanding
        .parse::<u128>()
        .unwrap_or(0)
        .saturating_sub(held)
}

/// The intent has a chain transaction, an open dispatch attempt, or a submission with an unknown outcome.
fn maybe_sent(g: &crate::treasury::IntentAggregate) -> bool {
    !g.chain_txs.is_empty()
        || g.intent.status == Status::SubmissionUnknown
        || g.attempts.iter().any(|t| {
            t.state == AttemptState::SubmissionUnknown
                || t.phase == Phase::Dispatch && t.state != AttemptState::FailedSource
        })
}

/// Release held allocations. Refused while a leg was or may have been sent: releasing then would let the
/// obligation be paid twice. That includes funds parked in a destination claim, which the supplier can still
/// reclaim. Accept or reconcile first. Only a source failure recorded on the attempt is proof of non-execution.
fn release_held(
    d: &mut Delta,
    st: &SupplierState,
    s: &crate::treasury::BackendStore,
    invoice_id: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    for a in st
        .allocations
        .values()
        .filter(|a| a.invoice_id == invoice_id && a.state == AllocState::Held)
    {
        let sent = s.intents.values().any(|g| {
            g.intent.org_id == a.org_id
                && (g.intent.digest == a.leg_id && maybe_sent(g)
                    || g.provider_message.as_ref().is_some_and(|m| {
                        crate::treasury::settlement_fact_id(&a.org_id, &g.intent.id, &m.message_key)
                            == a.fact_id
                    }))
        });
        if sent {
            return Err(state_conflict(trace_id));
        }
    }
    for a in st
        .allocations
        .values()
        .filter(|a| a.invoice_id == invoice_id && a.state == AllocState::Held)
    {
        let mut r = a.clone();
        r.state = AllocState::Released;
        d.allocations.push(r);
    }
    Ok(())
}

/// Finance decision on an obligation. ACCEPT converts one held allocation into a settled amount, so the
/// outstanding balance only shrinks on this explicit step; the rest of the decisions move the lifecycle.
pub async fn decide_invoice(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    invoice_id: &str,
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
    if !is_valid_uuid_v4(invoice_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let body: DecideInvoiceInput = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if body.reason.trim().is_empty() || body.reason.chars().count() > 200 {
        return Err(ApiError::invalid_request(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "decideInvoice", trace_id)? {
        return Ok(cached);
    }
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, &org, trace_id).await?;
    let mut rec = st
        .invoices
        .get(invoice_id)
        .filter(|i| i.org_id == org && i.treasury_id == treasury_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    if rec.invoice.revision != body.revision {
        return Err(state_conflict(trace_id));
    }
    let mut d = Delta::default();
    let mut decided = 0u128;
    let s = rec.invoice.state.clone();
    let held = matches!(
        s,
        InvoiceState::Reserved | InvoiceState::FinanceAcceptancePending
    );
    match body.decision {
        DecideInvoiceInputDecision::Accept => {
            if !held || !is_hash(&body.fact_id) || !is_hash(&body.leg_id) {
                return Err(if held {
                    ApiError::invalid_request(trace_id)
                } else {
                    state_conflict(trace_id)
                });
            }
            let alloc = st
                .allocations
                .values()
                .find(|a| {
                    a.invoice_id == invoice_id
                        && a.state == AllocState::Held
                        && a.fact_id == body.fact_id
                        && a.leg_id == body.leg_id
                })
                .cloned()
                .ok_or_else(|| state_conflict(trace_id))?;
            // Evidence under review, or none accepted under the pinned rule, blocks further credit (EVD-07).
            crate::b07::check_credit(backend, &org, treasury_id, invoice_id, trace_id).await?;
            // Separation of duties: whoever raised the payment cannot accept it.
            if alloc.created_by == ctx.session.user.id {
                return Err(ApiError::duty_conflict(trace_id));
            }
            let accepted = crate::treasury::parse_canonical_amount(&body.amount)
                .ok()
                .filter(|v| *v > 0 && *v <= alloc.amount)
                .ok_or_else(|| {
                    unprocessable(
                        ErrorCode::InvalidAmount,
                        "The accepted amount is not valid.",
                        "Accept a positive amount no larger than the allocation.",
                        trace_id,
                    )
                })?;
            // Accept only what the fact's receipt delivered, once, and only from a balanced journal.
            // A fact that resolves to no receipt cannot bound the amount, so it is refused, not capped.
            let facts = {
                let s = backend.store.read().expect("backend read lock");
                crate::treasury::settlement_facts(&s, &org, treasury_id, &alloc.fact_id)
            };
            {
                let f = facts.ok_or_else(|| state_conflict(trace_id))?;
                // The receipt must belong to this leg and have paid the held payee in the invoice's asset.
                let payee = st
                    .payees
                    .get(&alloc.payee_id)
                    .ok_or_else(|| state_conflict(trace_id))?;
                let address = &payee.payee.address;
                if f.leg_id != alloc.leg_id
                    || !f.beneficiary.eq_ignore_ascii_case(address)
                    || f.bound_beneficiary != crate::intents::bound_beneficiary(address)
                    || [&f.receipt_asset, &payee.payee.asset, &rec.invoice.asset]
                        .iter()
                        .any(|a| **a != f.destination_asset)
                {
                    return Err(state_conflict(trace_id));
                }
                let received = crate::reports::asset_scale(&f.destination_asset)
                    .and_then(|from| scale_exact(f.received, u32::from(from), rec.invoice.scale))
                    .ok_or_else(|| {
                        unprocessable(
                            ErrorCode::InvalidAmount,
                            "The received amount cannot be expressed in the invoice's units.",
                            "Reconcile the receipt before accepting it.",
                            trace_id,
                        )
                    })?;
                let taken: u128 = st
                    .allocations
                    .values()
                    .filter(|a| {
                        a.org_id == org
                            && a.fact_id == alloc.fact_id
                            && a.state == AllocState::Accepted
                    })
                    .filter_map(|a| a.accepted)
                    .sum();
                // Funds still parked in the destination claim were not paid to the supplier.
                if !f.balanced || f.liability > 0 || f.disposition == "CLAIM_FUNDED" {
                    return Err(state_conflict(trace_id));
                }
                if taken.saturating_add(accepted) > received {
                    return Err(unprocessable(
                        ErrorCode::InvalidAmount,
                        "The accepted amount exceeds what the receipt delivered.",
                        "Accept no more than the unaccepted received amount.",
                        trace_id,
                    ));
                }
            }
            crate::b08::gate_accept(backend, &st, &rec, &alloc, accepted, trace_id).await?;
            decided = accepted;
            let left = rec
                .invoice
                .outstanding
                .parse::<u128>()
                .ok()
                .and_then(|o| o.checked_sub(accepted))
                .ok_or_else(|| state_conflict(trace_id))?;
            rec.invoice.outstanding = left.to_string();
            // Other legs of the same plan still hold their share: the invoice stays reserved for them.
            let others_held = st.allocations.values().any(|a| {
                a.invoice_id == invoice_id && a.state == AllocState::Held && a.id != alloc.id
            });
            rec.invoice.state = if others_held {
                s
            } else if left == 0 {
                InvoiceState::Paid
            } else {
                InvoiceState::Partial
            };
            let mut a = alloc;
            a.state = AllocState::Accepted;
            a.accepted = Some(accepted);
            d.allocations.push(a);
        }
        DecideInvoiceInputDecision::Dispute => {
            if matches!(
                s,
                InvoiceState::Disputed | InvoiceState::Paid | InvoiceState::Closed
            ) {
                return Err(state_conflict(trace_id));
            }
            {
                let bs = backend.store.read().expect("backend read lock");
                release_held(&mut d, &st, &bs, invoice_id, trace_id)?;
            }
            rec.invoice.state = InvoiceState::Disputed;
        }
        DecideInvoiceInputDecision::Resolve => {
            if s != InvoiceState::Disputed {
                return Err(state_conflict(trace_id));
            }
            rec.invoice.state = if rec.invoice.outstanding == rec.invoice.amount {
                InvoiceState::Open
            } else {
                InvoiceState::Partial
            };
        }
        DecideInvoiceInputDecision::Close => {
            if matches!(s, InvoiceState::Paid | InvoiceState::Closed) {
                return Err(state_conflict(trace_id));
            }
            {
                let bs = backend.store.read().expect("backend read lock");
                release_held(&mut d, &st, &bs, invoice_id, trace_id)?;
            }
            rec.invoice.state = InvoiceState::Closed;
        }
    }
    d.decisions.push(DecisionRec {
        id: auth.new_uuid(),
        org_id: org.clone(),
        treasury_id: treasury_id.to_owned(),
        invoice_id: invoice_id.to_owned(),
        leg_id: if is_hash(&body.leg_id) {
            body.leg_id.clone()
        } else {
            ZERO_HASH.to_owned()
        },
        fact_id: if is_hash(&body.fact_id) {
            body.fact_id.clone()
        } else {
            ZERO_HASH.to_owned()
        },
        actor_id: ctx.session.user.id.clone(),
        decision: match body.decision {
            DecideInvoiceInputDecision::Accept => "ACCEPT",
            DecideInvoiceInputDecision::Dispute => "DISPUTE",
            DecideInvoiceInputDecision::Resolve => "RESOLVE",
            DecideInvoiceInputDecision::Close => "CLOSE",
        },
        amount: decided,
        reason: body.reason.clone(),
        prior_revision: body.revision,
    });
    rec.invoice.revision += 1;
    let out = rec.invoice.clone();
    d.invoices.push(rec);
    commit(backend, &mut st, &org, d, trace_id).await?;
    audit(
        backend,
        auth,
        &org,
        treasury_id,
        &ctx.session.user.id,
        "INVOICE_DECIDED",
        &out.id,
        trace_id,
    );
    drop(st);
    let json = serialize_json_str(&out, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "decideInvoice",
        StatusCode::OK,
        json.clone(),
    );
    Ok(json_cached_response(StatusCode::OK, json))
}

/// Reserve part of an obligation for one payment leg (routed as POST .../invoices/{invoiceId}/allocations).
/// A held or unaccepted earlier allocation blocks a new one; the payee must still be approvable.
#[allow(clippy::too_many_arguments)]
pub async fn reserve_allocation(
    auth: &AuthState,
    backend: &BackendState,
    org_id: &str,
    invoice_id: &str,
    payee_id: &str,
    leg_id: &str,
    fact_id: &str,
    amount: u128,
    actor: &str,
    trace_id: &str,
) -> Result<AllocRec, ApiError> {
    if !is_hash(leg_id) || !is_hash(fact_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, org_id, trace_id).await?;
    let mut rec = st
        .invoices
        .get(invoice_id)
        .filter(|i| i.org_id == org_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    if let Some(a) = st
        .allocations
        .values()
        .find(|a| a.invoice_id == invoice_id && a.fact_id == fact_id)
    {
        return if a.payee_id == payee_id && a.leg_id == leg_id && a.amount == amount {
            Ok(a.clone())
        } else {
            Err(state_conflict(trace_id))
        };
    }
    match rec.invoice.state {
        InvoiceState::Open | InvoiceState::Partial => {}
        InvoiceState::Reserved
        | InvoiceState::InFlight
        | InvoiceState::FinanceAcceptancePending => return Err(acceptance_pending(trace_id)),
        _ => return Err(state_conflict(trace_id)),
    }
    if st
        .allocations
        .values()
        .any(|a| a.invoice_id == invoice_id && a.leg_id == leg_id && a.state == AllocState::Held)
    {
        return Err(state_conflict(trace_id));
    }
    if amount == 0 || amount > unheld(&st, &rec.invoice) {
        return Err(unprocessable(
            ErrorCode::InvalidAmount,
            "The amount exceeds what is still owed.",
            "Allocate no more than the outstanding amount.",
            trace_id,
        ));
    }
    // The payee must belong to this supplier and still be the verified destination.
    let payee = st
        .payees
        .get(payee_id)
        .filter(|p| p.org_id == org_id && p.payee.supplier_id == rec.invoice.supplier_id)
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    // The payee must be paid in the invoice's asset on its network (the pair is approved when the payee is added).
    if payee.payee.asset != rec.invoice.asset
        || !approved_pair(&payee.payee.network, &rec.invoice.asset)
    {
        return Err(state_conflict(trace_id));
    }
    check_payee_approvable(&st, org_id, payee_id, trace_id)?;
    crate::b08::gate_reserve(
        backend, auth, &st, &rec, payee_id, fact_id, amount, trace_id,
    )
    .await?;
    let a = AllocRec {
        id: auth.new_uuid(),
        org_id: org_id.to_owned(),
        treasury_id: rec.treasury_id.clone(),
        invoice_id: invoice_id.to_owned(),
        payee_id: payee_id.to_owned(),
        fact_id: fact_id.to_owned(),
        leg_id: leg_id.to_owned(),
        amount,
        accepted: None,
        state: AllocState::Held,
        created_by: actor.to_owned(),
    };
    rec.invoice.state = InvoiceState::Reserved;
    rec.invoice.revision += 1;
    let treasury_id = rec.treasury_id.clone();
    commit(
        backend,
        &mut st,
        org_id,
        Delta {
            invoices: vec![rec],
            allocations: vec![a.clone()],
            ..Delta::default()
        },
        trace_id,
    )
    .await?;
    audit(
        backend,
        auth,
        org_id,
        &treasury_id,
        actor,
        "ALLOCATION_RESERVED",
        &a.id,
        trace_id,
    );
    Ok(a)
}

/// The held payment finished at the destination and now waits for a finance decision.
pub async fn mark_finance_pending(
    backend: &BackendState,
    org_id: &str,
    invoice_id: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, org_id, trace_id).await?;
    let mut rec = st
        .invoices
        .get(invoice_id)
        .filter(|i| i.org_id == org_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    if rec.invoice.state != InvoiceState::Reserved {
        return Err(state_conflict(trace_id));
    }
    rec.invoice.state = InvoiceState::FinanceAcceptancePending;
    rec.invoice.revision += 1;
    commit(
        backend,
        &mut st,
        org_id,
        Delta {
            invoices: vec![rec],
            ..Delta::default()
        },
        trace_id,
    )
    .await
}

fn dispatchable(
    st: &SupplierState,
    org_id: &str,
    treasury_id: Option<&str>,
    allocation_id: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    let a = st
        .allocations
        .get(allocation_id)
        .filter(|a| a.org_id == org_id && treasury_id.is_none_or(|t| a.treasury_id == t))
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    if a.state != AllocState::Held {
        return Err(state_conflict(trace_id));
    }
    check_payee_approvable(st, org_id, &a.payee_id, trace_id)
}

/// Dispatch-time re-check: an approval bound to an allocation is stale once the destination changed
/// (PAYEE_STALE) or the hold is gone (STATE_CONFLICT).
pub async fn check_allocation_dispatchable(
    backend: &BackendState,
    org_id: &str,
    allocation_id: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, org_id, trace_id).await?;
    dispatchable(&st, org_id, None, allocation_id, trace_id)?;
    let now = crate::b08::system_secs();
    crate::b08::gate_dispatch(backend, &st, org_id, allocation_id, now, trace_id).await
}

/// Re-check at intent dispatch. An allocation is bound to an intent through its leg id, which equals the
/// intent digest.
/// shortcut: single-leg binding only, upgrade to plan leg ids when bindPlan lands. No allocation for the
/// digest means the intent is not a supplier payment and nothing is checked; a bound allocation that is
/// no longer held (released or accepted) or whose payee is stale blocks the dispatch.
pub async fn check_dispatch_for_leg(
    backend: &BackendState,
    org_id: &str,
    leg_id: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, org_id, trace_id).await?;
    let bound: Vec<String> = st
        .allocations
        .values()
        .filter(|a| a.org_id == org_id && a.leg_id == leg_id)
        .map(|a| a.id.clone())
        .collect();
    for id in bound {
        dispatchable(&st, org_id, None, &id, trace_id)?;
        let now = crate::b08::system_secs();
        crate::b08::gate_dispatch(backend, &st, org_id, &id, now, trace_id).await?;
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReserveAllocationInput {
    #[serde(rename = "payeeId")]
    payee_id: String,
    #[serde(rename = "legId")]
    leg_id: String,
    #[serde(rename = "factId")]
    fact_id: String,
    amount: String,
    #[serde(rename = "milestoneId", default)]
    milestone_id: Option<String>,
}

#[derive(Serialize)]
struct AllocationOut<'a> {
    id: &'a str,
    #[serde(rename = "invoiceId")]
    invoice_id: &'a str,
    #[serde(rename = "payeeId")]
    payee_id: &'a str,
    #[serde(rename = "legId")]
    leg_id: &'a str,
    #[serde(rename = "factId")]
    fact_id: &'a str,
    amount: String,
    state: &'static str,
}

/// POST /treasuries/{treasuryId}/invoices/{invoiceId}/allocations: raise a held payment against an obligation.
pub async fn reserve_allocation_route(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    invoice_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::HumanWrite,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let org = ctx.session.user.org_id.clone();
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    if !is_valid_uuid_v4(invoice_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let body: ReserveAllocationInput =
        parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    let amount = crate::treasury::parse_canonical_amount(&body.amount)
        .map_err(|_| ApiError::invalid_amount(trace_id))?;
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "reserveAllocation", trace_id)? {
        return Ok(cached);
    }
    // Scope: the invoice must belong to the path treasury.
    {
        let store = supplier_store(backend);
        let mut st = store.lock().await;
        ensure_loaded(backend, &mut st, &org, trace_id).await?;
        st.invoices
            .get(invoice_id)
            .filter(|i| i.org_id == org && i.treasury_id == treasury_id)
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        if let Some(m) = &body.milestone_id {
            crate::b08::bind_milestone(backend, &st, &org, invoice_id, &body.fact_id, m, trace_id)
                .await?;
        }
    }
    let a = reserve_allocation(
        auth,
        backend,
        &org,
        invoice_id,
        &body.payee_id,
        &body.leg_id,
        &body.fact_id,
        amount,
        &ctx.session.user.id,
        trace_id,
    )
    .await?;
    let json = serialize_json_str(
        &AllocationOut {
            id: &a.id,
            invoice_id: &a.invoice_id,
            payee_id: &a.payee_id,
            leg_id: &a.leg_id,
            fact_id: &a.fact_id,
            amount: a.amount.to_string(),
            state: a.state.as_str(),
        },
        trace_id,
    )
    .await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "reserveAllocation",
        StatusCode::CREATED,
        json.clone(),
    );
    Ok(json_cached_response(StatusCode::CREATED, json))
}

/// POST /treasuries/{treasuryId}/allocations/{allocationId}/dispatch-check: 200 when still dispatchable,
/// PAYEE_STALE / STATE_CONFLICT otherwise. Never cached: a replayed check must see current state.
pub async fn check_allocation_route(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    allocation_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::Signer,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let org = ctx.session.user.org_id.clone();
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, &org, trace_id).await?;
    dispatchable(&st, &org, Some(treasury_id), allocation_id, trace_id)?;
    let now = auth.now_secs();
    crate::b08::gate_dispatch(backend, &st, &org, allocation_id, now, trace_id).await?;
    drop(st);
    let ack = orbitra_rail_common::Ack {
        id: allocation_id.to_owned(),
        accepted: true,
    };
    let json = serialize_json_str(&ack, trace_id).await?;
    Ok(json_cached_response(StatusCode::OK, json))
}

/// Decisions of one treasury (optionally one invoice) in decision order with their invoice number, cut at
/// `snap` (index into the append-only decision list; None pins the current end). Returns the pinned cut.
pub async fn decisions_snapshot(
    backend: &BackendState,
    org_id: &str,
    treasury_id: &str,
    invoice_id: Option<&str>,
    snap: Option<usize>,
    trace_id: &str,
) -> Result<(usize, Vec<(usize, DecisionRec, String)>), ApiError> {
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, org_id, trace_id).await?;
    let cut = snap.unwrap_or(st.decisions.len()).min(st.decisions.len());
    let rows = st.decisions[..cut]
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            d.org_id == org_id
                && d.treasury_id == treasury_id
                && invoice_id.is_none_or(|i| d.invoice_id == i)
        })
        .map(|(i, d)| {
            let n = st
                .invoices
                .get(&d.invoice_id)
                .map(|i| i.invoice.invoice_number.clone())
                .unwrap_or_default();
            (i, d.clone(), n)
        })
        .collect();
    Ok((cut, rows))
}

/// A plan as created: the legs with the amounts they resolve to against the invoice outstanding.
#[derive(Clone, Debug)]
pub struct PlanRec {
    pub plan: Plan,
    pub org_id: String,
    pub treasury_id: String,
    pub invoice_id: String,
    pub policy_id: String,
    pub amounts: Vec<u128>,
}

fn keccak(parts: &[&[u8]]) -> [u8; 32] {
    use sha3::{Digest, Keccak256};
    let mut h = Keccak256::new();
    for p in parts {
        h.update((p.len() as u32).to_be_bytes());
        h.update(p);
    }
    h.finalize().into()
}

/// Fixed legs take their amount; bps legs split the rest by largest remainder (ties to the lower position).
fn resolve_leg_amounts(legs: &[Leg], outstanding: u128) -> Option<Vec<u128>> {
    let fixed: u128 = legs
        .iter()
        .filter_map(|l| l.fixed.as_ref()?.parse::<u128>().ok())
        .sum();
    let rest = outstanding.checked_sub(fixed)?;
    let mut out = Vec::with_capacity(legs.len());
    let mut rems = Vec::new();
    for (i, l) in legs.iter().enumerate() {
        match (&l.fixed, l.bps) {
            (Some(f), _) => out.push(f.parse().ok()?),
            (None, Some(b)) => {
                let n = rest.checked_mul(u128::from(b))?;
                out.push(n / 10_000);
                rems.push((n % 10_000, i));
            }
            _ => return None,
        }
    }
    let mut left = rest.checked_sub(
        legs.iter()
            .zip(&out)
            .filter(|(l, _)| l.bps.is_some())
            .map(|(_, a)| *a)
            .sum(),
    )?;
    rems.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for (_, i) in rems {
        if left == 0 {
            break;
        }
        out[i] += 1;
        left -= 1;
    }
    out.iter().all(|a| *a > 0).then_some(out)
}

/// POST /treasuries/{treasuryId}/invoices/{invoiceId}/plans: draft the legs that will pay an obligation.
pub async fn create_plan_route(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    invoice_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::HumanWrite,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let org = ctx.session.user.org_id.clone();
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    if !is_valid_uuid_v4(invoice_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let body: CreatePlanInput = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if !is_valid_uuid_v4(&body.quote_id) || !is_valid_uuid_v4(&body.policy_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let deadline = crate::treasury::parse_rfc3339_utc_seconds(&body.deadline)
        .map_err(|_| ApiError::invalid_request(trace_id))?;
    if deadline <= auth.now_secs() {
        return Err(unprocessable(
            ErrorCode::StaleQuote,
            "The plan deadline has passed.",
            "Choose a later deadline.",
            trace_id,
        ));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "createPlan", trace_id)? {
        return Ok(cached);
    }
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, &org, trace_id).await?;
    let inv = st
        .invoices
        .get(invoice_id)
        .filter(|i| i.org_id == org && i.treasury_id == treasury_id)
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    if inv.invoice.revision != body.revision
        || !matches!(
            inv.invoice.state,
            InvoiceState::Open | InvoiceState::Partial
        )
    {
        return Err(state_conflict(trace_id));
    }
    let outstanding = unheld(&st, &inv.invoice);
    orbitra_rail_common::validate_legs(&body.legs, outstanding, 0).map_err(|code| {
        let code = serde_json::from_value(serde_json::Value::String(code.to_owned()))
            .unwrap_or(ErrorCode::InvalidRequest);
        unprocessable(
            code,
            "The legs do not add up.",
            "Fix the leg amounts.",
            trace_id,
        )
    })?;
    for l in &body.legs {
        let p = st
            .payees
            .get(&l.payee_version_id)
            .filter(|p| p.org_id == org && p.payee.supplier_id == inv.invoice.supplier_id)
            .ok_or_else(|| ApiError::not_found(trace_id))?;
        if p.payee.address != l.beneficiary || p.payee.asset != inv.invoice.asset {
            return Err(state_conflict(trace_id));
        }
        check_payee_approvable(&st, &org, &l.payee_version_id, trace_id)?;
    }
    let amounts = resolve_leg_amounts(&body.legs, outstanding).ok_or_else(|| {
        unprocessable(
            ErrorCode::InvalidAmount,
            "The legs cannot be paid from the amount owed.",
            "Allocate no more than the outstanding amount.",
            trace_id,
        )
    })?;
    let mut enc: Vec<Vec<u8>> = vec![
        invoice_id.into(),
        body.revision.to_be_bytes().to_vec(),
        body.quote_id.clone().into(),
        body.policy_id.clone().into(),
        body.deadline.clone().into(),
    ];
    for (l, a) in body.legs.iter().zip(&amounts) {
        enc.push(
            format!(
                "{}|{}|{}|{}|{}",
                l.position, l.beneficiary, l.payee_version_id, l.minimum, a
            )
            .into(),
        );
    }
    let refs: Vec<&[u8]> = std::iter::once(b"ORBITRA/PLAN/1".as_slice())
        .chain(enc.iter().map(Vec::as_slice))
        .collect();
    let plan = Plan {
        id: auth.new_uuid(),
        obligation_id: invoice_id.to_owned(),
        revision: body.revision,
        legs: body.legs,
        digest: format!("0x{}", hex_lower(&keccak(&refs))),
        quote_id: body.quote_id,
        deadline: body.deadline,
        state: PlanState::Draft,
    };
    st.plans.insert(
        plan.id.clone(),
        PlanRec {
            plan: plan.clone(),
            org_id: org.clone(),
            treasury_id: treasury_id.to_owned(),
            invoice_id: invoice_id.to_owned(),
            policy_id: body.policy_id,
            amounts,
        },
    );
    drop(st);
    audit(
        backend,
        auth,
        &org,
        treasury_id,
        &ctx.session.user.id,
        "PLAN_CREATED",
        &plan.id,
        trace_id,
    );
    let json = serialize_json_str(&plan, trace_id).await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "createPlan",
        StatusCode::CREATED,
        json.clone(),
    );
    Ok(json_cached_response(StatusCode::CREATED, json))
}

/// POST /treasuries/{treasuryId}/plans/{planId}/intents: lock the plan and hold one allocation per leg,
/// atomically. A leg's id is keyed like the settlement ledger (keccak over the plan digest and position).
/// shortcut: stops at the held allocations; the per-leg intents are created from them by the dispatch path.
pub async fn bind_plan_route(
    auth: &AuthState,
    backend: &BackendState,
    treasury_id: &str,
    plan_id: &str,
    req: Request,
    trace_id: &str,
) -> Result<Response, ApiError> {
    let ctx = auth_mutation(
        auth,
        backend,
        req,
        Permission::HumanWrite,
        true,
        Some(treasury_id),
        trace_id,
    )
    .await?;
    let org = ctx.session.user.org_id.clone();
    check_treasury_exists(backend, &org, treasury_id, trace_id)?;
    if !is_valid_uuid_v4(plan_id) {
        return Err(ApiError::invalid_request(trace_id));
    }
    let body: BindPlanInput = parse_json_body(&ctx.headers, &ctx.body_bytes, trace_id).await?;
    if !is_hash(&body.digest) || !is_hash(&body.nonce) {
        return Err(ApiError::invalid_request(trace_id));
    }
    if let Some(cached) = lookup_idem(auth, backend, &ctx, "bindPlan", trace_id)? {
        return Ok(cached);
    }
    let store = supplier_store(backend);
    let mut st = store.lock().await;
    ensure_loaded(backend, &mut st, &org, trace_id).await?;
    let rec = st
        .plans
        .get(plan_id)
        .filter(|p| p.org_id == org && p.treasury_id == treasury_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    if rec.plan.state != PlanState::Draft
        || rec.plan.digest != body.digest
        || rec.plan.revision != body.revision
        || crate::treasury::parse_rfc3339_utc_seconds(&rec.plan.deadline).unwrap_or(0)
            <= auth.now_secs()
    {
        return Err(state_conflict(trace_id));
    }
    let mut inv = st
        .invoices
        .get(&rec.invoice_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found(trace_id))?;
    if inv.invoice.revision != rec.plan.revision
        || !matches!(
            inv.invoice.state,
            InvoiceState::Open | InvoiceState::Partial
        )
    {
        return Err(state_conflict(trace_id));
    }
    let digest = decode_hex(rec.plan.digest.trim_start_matches("0x"))
        .ok_or_else(|| ApiError::invalid_request(trace_id))?;
    let nonce = decode_hex(body.nonce.trim_start_matches("0x"))
        .ok_or_else(|| ApiError::invalid_request(trace_id))?;
    let mut allocs = Vec::new();
    for (l, amount) in rec.plan.legs.iter().zip(&rec.amounts) {
        check_payee_approvable(&st, &org, &l.payee_version_id, trace_id)?;
        let pos = [u8::try_from(l.position).map_err(|_| ApiError::invalid_request(trace_id))?];
        // A plan leg names no milestone, so an invoice with milestones is refused here.
        crate::b08::gate_reserve(
            backend,
            auth,
            &st,
            &inv,
            &l.payee_version_id,
            "",
            *amount,
            trace_id,
        )
        .await?;
        allocs.push(AllocRec {
            id: auth.new_uuid(),
            org_id: org.clone(),
            treasury_id: treasury_id.to_owned(),
            invoice_id: rec.invoice_id.clone(),
            payee_id: l.payee_version_id.clone(),
            fact_id: format!(
                "0x{}",
                hex_lower(&keccak(&[b"ORBITRA/FACT/1", &digest, &nonce, &pos]))
            ),
            leg_id: format!(
                "0x{}",
                hex_lower(&keccak(&[b"ORBITRA/LEG/1", &digest, &pos]))
            ),
            amount: *amount,
            accepted: None,
            state: AllocState::Held,
            created_by: ctx.session.user.id.clone(),
        });
    }
    inv.invoice.state = InvoiceState::Reserved;
    inv.invoice.revision += 1;
    let revision = inv.invoice.revision;
    commit(
        backend,
        &mut st,
        &org,
        Delta {
            invoices: vec![inv],
            allocations: allocs,
            ..Delta::default()
        },
        trace_id,
    )
    .await?;
    if let Some(p) = st.plans.get_mut(plan_id) {
        p.plan.state = PlanState::Locked;
    }
    drop(st);
    audit(
        backend,
        auth,
        &org,
        treasury_id,
        &ctx.session.user.id,
        "PLAN_BOUND",
        plan_id,
        trace_id,
    );
    let json = serialize_json_str(
        &RevisionAck {
            id: plan_id.to_owned(),
            revision,
        },
        trace_id,
    )
    .await?;
    save_idem(
        auth,
        backend,
        &ctx,
        "bindPlan",
        StatusCode::CREATED,
        json.clone(),
    );
    Ok(json_cached_response(StatusCode::CREATED, json))
}

fn decode_hex(h: &str) -> Option<Vec<u8>> {
    (h.len().is_multiple_of(2) && h.is_ascii())
        .then(|| {
            (0..h.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&h[i..i + 2], 16).ok())
                .collect()
        })
        .flatten()
}
