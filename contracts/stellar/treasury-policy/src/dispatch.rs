use crate::storage::{
    calendar_check, or_exception, payee_check, payee_groups, payee_slot, pool_committed,
    required_approvals, roll_sum, typed_beneficiary_ok, Limits, PoolDef, RollEntry, RuleException,
    MAX_ADMINS, MAX_ATOMIC_I128, MAX_PAYEE_ALIASES, MAX_PAYEE_GROUPS, MAX_POOLS, MAX_POOL_MEMBERS,
    MAX_ROLL_ENTRIES, ROLL_WINDOW_SECS, SOFT_MONTHLY, SOFT_PAYEE_CAP, SOFT_WEEKLY,
};
use soroban_sdk::{xdr::ToXdr, Address, Bytes, BytesN, Vec};

use crate::storage::{
    asset_is_paused, asset_key_is_canonical, compute_cfg_digest, compute_intent_digest,
    compute_intent_digest_v2, compute_state_commitment, ensure_disjoint, estimate_intent_bytes,
    is_zero_b32, push_address, route_is_paused, validate_intent_with_backend,
    validate_proposer_and_grant_with_backend, validate_tail, validate_unique_set, BoundIntent,
    ContractError, IntentV2Tail, PolicyBackend, RailSlots, MAX_GUARDIANS, MAX_PAUSED_ASSETS,
    OUTCOME_ABSENT, OUTCOME_DISPATCHED, OUTCOME_HELD, ROUTE_CCTP_OUT, ROUTE_ITS_OUT, ROUTE_OFT_OUT,
    SECONDS_PER_DAY,
};

pub const CFG_ACTION_SET_THRESHOLD: u32 = 1;
/// A config approval lives at most 7 days so a stale signature cannot be banked.
pub const CFG_APPROVAL_MAX_SECS: u64 = 7 * SECONDS_PER_DAY;

/// GOV-01: the digest the current admin set must sign for the next critical config change.
pub fn cfg_digest_for<B: PolicyBackend>(
    backend: &B,
    action: u32,
    payload_hash: &BytesN<32>,
) -> Result<BytesN<32>, ContractError> {
    Ok(compute_cfg_digest(
        backend.env(),
        &backend.get_epoch()?,
        &backend.network_id(),
        &backend.current_contract_address(),
        backend.cfg_seq()?,
        action,
        payload_hash,
    ))
}

/// An admin signs one config digest. Payment approvers who are not admins are rejected; a repeat
/// by the same admin is a no-op so one human contributes once.
pub fn exec_cfg_approve<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    digest: BytesN<32>,
    until: u64,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    backend.check_resource_bounds(64, 96)?;
    let now = backend.ledger_timestamp();
    if until <= now || until > now.saturating_add(CFG_APPROVAL_MAX_SECS) {
        return Err(ContractError::Expired);
    }
    // Renewal replaces an earlier expiry; the count is per admin, so a repeat never adds a vote.
    let slot = cfg_approval_slot(backend, &digest);
    backend.set_approval(&slot, &admin, until)?;
    backend.extend_instance_ttl();
    Ok(())
}

/// Config approvals live under a derived digest so `cfg_approve` can never count as approval of a
/// payment intent that shares the approval storage.
fn cfg_approval_slot<B: PolicyBackend>(backend: &B, digest: &BytesN<32>) -> BytesN<32> {
    let mut buf = Bytes::from_slice(backend.env(), b"ORBITRA/CFGAPPROVAL/1\0");
    buf.extend_from_array(&digest.to_array());
    backend.env().crypto().sha256(&buf).to_bytes()
}

/// Consume the admin quorum for one action when a quorum above one is configured.
fn consume_quorum<B: PolicyBackend>(
    backend: &mut B,
    action: u32,
    payload: &Bytes,
) -> Result<(), ContractError> {
    if backend.cfg_threshold()? <= 1 {
        return Ok(());
    }
    let digest = quorum_digest(backend, action, payload)?;
    cfg_quorum_check(backend, &digest)?;
    backend.bump_cfg_seq()
}

/// The digest admins sign for rolling-off (`[0]`), `set_rails` (rails XDR), `rollback` (previous wasm
/// hash) and a pool cap increase (`PoolDef` XDR).
pub fn quorum_digest<B: PolicyBackend>(
    backend: &B,
    action: u32,
    payload: &Bytes,
) -> Result<BytesN<32>, ContractError> {
    let hash = backend.env().crypto().sha256(payload).to_bytes();
    cfg_digest_for(backend, action, &hash)
}

/// Count distinct current admins holding an unexpired approval for `digest`; fail below the threshold.
pub fn cfg_quorum_check<B: PolicyBackend>(
    backend: &mut B,
    digest: &BytesN<32>,
) -> Result<(), ContractError> {
    let now = backend.ledger_timestamp();
    let slot = cfg_approval_slot(backend, digest);
    let mut valid: u32 = 0;
    for admin in backend.get_admins()?.iter() {
        if let Some(until) = backend.get_approval(&slot, &admin)? {
            if until > now {
                valid = valid.saturating_add(1);
            }
        }
    }
    if valid < backend.cfg_threshold()? {
        return Err(ContractError::Auth);
    }
    Ok(())
}

/// Change the quorum threshold. Needs the current quorum on the digest for (seq, new threshold);
/// the sequence bump makes the approvals single-use.
pub fn exec_set_cfg_threshold<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    threshold: u32,
) -> Result<(), ContractError> {
    let admins = backend.get_admins()?;
    if !admins.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    if threshold == 0 || threshold > admins.len() {
        return Err(ContractError::State);
    }
    let payload = backend
        .env()
        .crypto()
        .sha256(&Bytes::from_array(backend.env(), &threshold.to_be_bytes()))
        .to_bytes();
    let digest = cfg_digest_for(backend, CFG_ACTION_SET_THRESHOLD, &payload)?;
    cfg_quorum_check(backend, &digest)?;
    backend.set_cfg_threshold(threshold)?;
    backend.bump_cfg_seq()?;
    backend.extend_instance_ttl();
    Ok(())
}

pub const CFG_ACTION_ROTATE_ADMINS: u32 = 3;

/// GOV-08: replace the admin set with the current quorum's consent. The new set must stay disjoint
/// from other roles, keep at least max(threshold, 2) keys and still cover the active policy's
/// approval threshold. Approvals are single-use (cfg_seq bump), a pending policy queued under the
/// old set is dropped, and the effective admin-set version increments for audit.
pub fn exec_rotate_admins<B: PolicyBackend>(
    backend: &mut B,
    caller: Address,
    new_admins: Vec<Address>,
) -> Result<(), ContractError> {
    let admins = backend.get_admins()?;
    if !admins.contains(&caller) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&caller)?;
    validate_unique_set(&new_admins, 1, MAX_ADMINS, ContractError::Auth)?;
    if new_admins.len() < backend.cfg_threshold()?.max(2) {
        return Err(ContractError::Auth);
    }
    ensure_disjoint(&new_admins, &backend.get_operators()?, ContractError::Auth)?;
    ensure_disjoint(
        &new_admins,
        &backend.get_rails()?.wired(backend.env()),
        ContractError::Auth,
    )?;
    ensure_disjoint(&new_admins, &backend.get_guardians()?, ContractError::Auth)?;
    if new_admins.contains(backend.current_contract_address()) {
        return Err(ContractError::Auth);
    }
    let current = backend.get_current_version()?;
    if current > 0 {
        let rules = backend
            .peek_policy(current)?
            .ok_or(ContractError::Version)?;
        let kept = rules
            .approvers
            .iter()
            .filter(|a| new_admins.contains(a))
            .count() as u32;
        if kept < rules.threshold {
            return Err(ContractError::Approval);
        }
    }

    let mut buf = Bytes::new(backend.env());
    for a in new_admins.iter() {
        push_address(&mut buf, &a);
    }
    let payload = backend.env().crypto().sha256(&buf).to_bytes();
    let digest = cfg_digest_for(backend, CFG_ACTION_ROTATE_ADMINS, &payload)?;
    cfg_quorum_check(backend, &digest)?;

    backend.set_admins(&new_admins)?;
    backend.set_pending(None)?;
    backend.bump_admins_version()?;
    backend.bump_cfg_seq()?;
    backend.extend_instance_ttl();
    Ok(())
}

/// GOV-11/15: define or resize a shared pool. The caps of all pools stay within the active
/// policy's exposure ceiling, a proposer sits in at most one pool, and members cannot change while
/// the pool has committed amount (so a release always finds the pool that was charged).
pub fn exec_set_pool<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    id: BytesN<32>,
    cap: i128,
    members: Vec<Address>,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    backend.check_resource_bounds(48, members.len().saturating_mul(64).saturating_add(96))?;
    if is_zero_b32(&id) || cap <= 0 {
        return Err(ContractError::State);
    }
    validate_unique_set(&members, 1, MAX_POOL_MEMBERS, ContractError::Auth)?;
    let pools = backend.get_pools()?;
    let mut next = Vec::new(backend.env());
    let mut total = cap;
    let mut existing = None;
    for p in pools.iter() {
        if p.id == id {
            existing = Some(p);
            continue;
        }
        for m in members.iter() {
            if p.members.contains(&m) {
                return Err(ContractError::Auth);
            }
        }
        total = total.checked_add(p.cap).ok_or(ContractError::Budget)?;
        next.push_back(p);
    }
    if let Some(old) = &existing {
        if old.members != members && pool_committed(backend, &id)? > 0 {
            return Err(ContractError::State);
        }
    } else if pools.len() >= MAX_POOLS {
        return Err(ContractError::State);
    }
    let current = backend.get_current_version()?;
    if current > 0 {
        let rules = backend
            .peek_policy(current)?
            .ok_or(ContractError::Version)?;
        if total > rules.exposure {
            return Err(ContractError::Budget);
        }
    }
    // A removed member escapes the cap, so that loosens it as much as raising the number.
    let loosened = existing
        .is_some_and(|old| cap > old.cap || old.members.iter().any(|m| !members.contains(&m)));
    let pool = PoolDef { id, cap, members };
    if loosened {
        let payload = pool.clone().to_xdr(backend.env());
        consume_quorum(backend, CFG_ACTION_RAISE_POOL, &payload)?;
    }
    next.push_back(pool);
    backend.set_pools(&next)?;
    backend.extend_instance_ttl();
    Ok(())
}

pub const CFG_ACTION_SET_LIMITS: u32 = 6;

/// The digest the admin quorum signs for `exec_set_limits`.
pub fn limits_digest<B: PolicyBackend>(
    backend: &B,
    limits: &Limits,
) -> Result<BytesN<32>, ContractError> {
    let env = backend.env();
    let payload = env.crypto().sha256(&limits.clone().to_xdr(env)).to_bytes();
    cfg_digest_for(backend, CFG_ACTION_SET_LIMITS, &payload)
}

/// GOV-14: replace the extra limits. Any change needs the quorum, because regrouping aliases can
/// widen a cap without changing a number.
pub fn exec_set_limits<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    limits: Limits,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    validate_limits(&limits)?;
    if limits.risk_at > 0 {
        // Without the rolling window a split across midnight would avoid the larger quorum.
        if !backend.rolling_on()? {
            return Err(ContractError::State);
        }
        let current = backend.get_current_version()?;
        let rules = backend
            .peek_policy(current)?
            .ok_or(ContractError::Version)?;
        if limits.risk_quorum <= rules.threshold || limits.risk_quorum > rules.approvers.len() {
            return Err(ContractError::Approval);
        }
    }
    let digest = limits_digest(backend, &limits)?;
    cfg_quorum_check(backend, &digest)?;
    backend.set_limits(&limits)?;
    backend.bump_cfg_seq()?;
    backend.extend_instance_ttl();
    Ok(())
}

fn validate_limits(l: &Limits) -> Result<(), ContractError> {
    for amount in [l.payee_cap, l.risk_at, l.weekly, l.monthly] {
        if !(0..=MAX_ATOMIC_I128).contains(&amount) {
            return Err(ContractError::Amount);
        }
    }
    if l.groups.len() > MAX_PAYEE_GROUPS || (l.payee_cap > 0 && l.groups.is_empty()) {
        return Err(ContractError::Recipient);
    }
    for (i, g) in l.groups.iter().enumerate() {
        if is_zero_b32(&g.id) || g.aliases.is_empty() || g.aliases.len() > MAX_PAYEE_ALIASES {
            return Err(ContractError::Recipient);
        }
        for (j, a) in g.aliases.iter().enumerate() {
            let repeated = g.aliases.iter().skip(j + 1).any(|b| b == a);
            if repeated || !typed_beneficiary_ok(&a) {
                return Err(ContractError::Recipient);
            }
        }
        // One alias belongs to one identity.
        for other in l.groups.iter().skip(i + 1) {
            if other.id == g.id || g.aliases.iter().any(|a| other.aliases.contains(&a)) {
                return Err(ContractError::Recipient);
            }
        }
    }
    Ok(())
}

/// GOV-18: record one reviewer for a waiver of `rule` on `digest`. The second reviewer must agree on
/// the same rule and expiry. An expired waiver may be replaced; a used or voided digest may not.
pub fn exec_approve_exception<B: PolicyBackend>(
    backend: &mut B,
    reviewer: Address,
    digest: BytesN<32>,
    rule: u32,
    until: u64,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&reviewer) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&reviewer)?;
    backend.check_resource_bounds(64, 256)?;
    if !(SOFT_WEEKLY..=SOFT_PAYEE_CAP).contains(&rule) {
        return Err(ContractError::State);
    }
    let now = backend.ledger_timestamp();
    if until <= now || until > now.saturating_add(CFG_APPROVAL_MAX_SECS) {
        return Err(ContractError::Expired);
    }
    if !matches!(backend.get_outcome(&digest)?, OUTCOME_ABSENT | OUTCOME_HELD) {
        return Err(ContractError::Replay);
    }
    let mut next = match backend.get_exception(&digest)? {
        Some(e) if now < e.until => e,
        _ => RuleException {
            rule,
            until,
            reviewers: Vec::new(backend.env()),
        },
    };
    if next.rule != rule || next.until != until {
        return Err(ContractError::Evidence);
    }
    if next.reviewers.contains(&reviewer) {
        return Err(ContractError::Replay);
    }
    next.reviewers.push_back(reviewer);
    backend.set_exception(&digest, &next)?;
    backend.extend_instance_ttl();
    Ok(())
}

/// GOV-12: switch the rolling 24h spend window on or off. Enabling is a tightening, disabling is
/// a loosening and therefore needs the admin quorum when one is configured.
pub fn exec_set_rolling<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    on: bool,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    if !on {
        if backend.get_limits()?.is_some_and(|l| l.risk_at > 0) {
            return Err(ContractError::State);
        }
        let payload = Bytes::from_array(backend.env(), &[0u8]);
        consume_quorum(backend, CFG_ACTION_ROLLING_OFF, &payload)?;
    } else if !backend.rolling_on()? {
        let log = seeded_roll_log(backend)?;
        backend.set_roll_log(&log)?;
    }
    backend.set_rolling_on(on)?;
    backend.extend_instance_ttl();
    Ok(())
}

pub const CFG_ACTION_ROLLING_OFF: u32 = 5;
pub const CFG_ACTION_SET_RAILS: u32 = 7;
pub const CFG_ACTION_ROLLBACK: u32 = 8;
pub const CFG_ACTION_RAISE_POOL: u32 = 9;

/// Starting the window (enabled, or first read after an upgrade) must not forget spend from the last 24h. The UTC-day counters give an upper
/// bound: yesterday's spend is dated to its last second and today's to now.
pub fn seeded_roll_log<B: PolicyBackend>(backend: &B) -> Result<Vec<RollEntry>, ContractError> {
    let mut log = Vec::new(backend.env());
    let current = backend.get_current_version()?;
    if current > 0 {
        let asset = backend
            .peek_policy(current)?
            .ok_or(ContractError::Version)?
            .asset;
        let now = backend.ledger_timestamp();
        let day = now / SECONDS_PER_DAY;
        let yesterday = day.saturating_sub(1);
        if day > 0 {
            let amount = backend.peek_used(&asset, yesterday)?;
            if amount > 0 {
                let ts = day * SECONDS_PER_DAY - 1;
                log.push_back(RollEntry { ts, amount });
            }
        }
        let amount = backend.peek_used(&asset, day)?;
        if amount > 0 {
            log.push_back(RollEntry { ts: now, amount });
        }
    }
    Ok(log)
}

pub fn exec_set_pause<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    paused: bool,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    backend.check_resource_bounds(32, 64)?;

    if backend.is_paused()? == paused {
        return Err(ContractError::State);
    }

    backend.set_paused(paused)?;
    backend.extend_instance_ttl();
    backend.emit_pause_changed(paused);
    Ok(())
}

pub fn exec_set_guardians<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    guardians: Vec<Address>,
) -> Result<(), ContractError> {
    let admins = backend.get_admins()?;
    if !admins.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;

    validate_unique_set(&guardians, 0, MAX_GUARDIANS, ContractError::Auth)?;
    ensure_disjoint(&guardians, &admins, ContractError::Auth)?;
    ensure_disjoint(&guardians, &backend.get_operators()?, ContractError::Auth)?;
    ensure_disjoint(
        &guardians,
        &backend.get_rails()?.wired(backend.env()),
        ContractError::Auth,
    )?;
    if guardians.contains(backend.current_contract_address()) {
        return Err(ContractError::Auth);
    }
    backend.check_resource_bounds(32, guardians.len().saturating_mul(64).saturating_add(64))?;

    backend.set_guardians(&guardians)?;
    backend.extend_instance_ttl();
    Ok(())
}

fn require_known_route(route: u32) -> Result<(), ContractError> {
    match route {
        ROUTE_CCTP_OUT | ROUTE_OFT_OUT | ROUTE_ITS_OUT => Ok(()),
        _ => Err(ContractError::Route),
    }
}

/// GOV-04/05: an admin or guardian pauses new risk on one route. Nothing else is reachable by a guardian.
pub fn exec_pause_route<B: PolicyBackend>(
    backend: &mut B,
    caller: Address,
    route: u32,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&caller) && !backend.get_guardians()?.contains(&caller) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&caller)?;
    backend.check_resource_bounds(32, 64)?;
    require_known_route(route)?;

    let mask = backend.route_pause_mask()?;
    let bit = 1u32 << route;
    if mask & bit != 0 {
        return Err(ContractError::State);
    }
    backend.set_route_pause_mask(mask | bit)?;
    backend.extend_instance_ttl();
    backend.emit_route_pause_changed(route, true);
    Ok(())
}

/// GOV-06: an admin or guardian pauses new risk on one canonical asset across every route.
pub fn exec_pause_asset<B: PolicyBackend>(
    backend: &mut B,
    caller: Address,
    asset: Bytes,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&caller) && !backend.get_guardians()?.contains(&caller) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&caller)?;
    backend.check_resource_bounds(32, 256)?;
    if !asset_key_is_canonical(&asset) {
        return Err(ContractError::Evidence);
    }
    let mut list = backend.get_paused_assets()?;
    if list.contains(&asset) || list.len() >= MAX_PAUSED_ASSETS {
        return Err(ContractError::State);
    }
    list.push_back(asset.clone());
    backend.set_paused_assets(&list)?;
    backend.extend_instance_ttl();
    Ok(())
}

/// Only an admin lifts an asset pause; guardians can never unpause.
pub fn exec_unpause_asset<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    asset: Bytes,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    let list = backend.get_paused_assets()?;
    let idx = list.first_index_of(&asset).ok_or(ContractError::State)?;
    let mut next = list;
    next.remove(idx);
    backend.set_paused_assets(&next)?;
    backend.extend_instance_ttl();
    Ok(())
}

/// Only an admin lifts a route pause; guardians can never unpause.
pub fn exec_unpause_route<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    route: u32,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    backend.check_resource_bounds(32, 64)?;
    require_known_route(route)?;

    let mask = backend.route_pause_mask()?;
    let bit = 1u32 << route;
    if mask & bit == 0 {
        return Err(ContractError::State);
    }
    backend.set_route_pause_mask(mask & !bit)?;
    backend.extend_instance_ttl();
    backend.emit_route_pause_changed(route, false);
    Ok(())
}

pub fn exec_revoke<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    version: u32,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    backend.check_resource_bounds(40, 64)?;

    let current = backend.get_current_version()?;
    if version == 0 || version > current || !backend.has_policy(version)? {
        return Err(ContractError::Version);
    }
    if backend.is_revoked(version)? {
        return Err(ContractError::State);
    }

    backend.set_revoked(version, true)?;
    backend.extend_instance_ttl();
    backend.emit_revoked(version);
    Ok(())
}

pub fn exec_remove<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    grant_id: BytesN<32>,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    backend.check_resource_bounds(40, 128)?;

    if is_zero_b32(&grant_id) {
        return Err(ContractError::Auth);
    }
    let mut stored = backend.get_grant(&grant_id)?.ok_or(ContractError::Auth)?;
    if stored.revoked {
        return Err(ContractError::State);
    }

    stored.revoked = true;
    backend.set_grant(&grant_id, &stored)?;
    backend.extend_instance_ttl();
    backend.emit_removed(grant_id);
    Ok(())
}

pub fn exec_pin_wasm<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    current_wasm_hash: BytesN<32>,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    backend.check_resource_bounds(32, 64)?;

    if is_zero_b32(&current_wasm_hash) {
        return Err(ContractError::State);
    }
    if backend.get_active_wasm()?.is_some() {
        return Err(ContractError::State);
    }

    backend.set_active_wasm(&current_wasm_hash)?;
    backend.extend_instance_ttl();
    backend.emit_wasm_pinned(current_wasm_hash);
    Ok(())
}

pub fn exec_upgrade<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    new_wasm_hash: BytesN<32>,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    // GOV-20, D-074: only a single test admin may upgrade directly; others use exec_upgrade_bound.
    if backend.cfg_threshold()? > 1 || backend.get_admins()?.len() != 1 {
        return Err(ContractError::State);
    }
    upgrade_inner(backend, new_wasm_hash)
}

fn upgrade_inner<B: PolicyBackend>(
    backend: &mut B,
    new_wasm_hash: BytesN<32>,
) -> Result<(), ContractError> {
    backend.check_resource_bounds(32, 64)?;

    if is_zero_b32(&new_wasm_hash) {
        return Err(ContractError::State);
    }
    if let Some(current) = backend.get_active_wasm()? {
        if current == new_wasm_hash {
            return Err(ContractError::State);
        }
        backend.set_prev_wasm(Some(&current))?;
    }

    backend.set_active_wasm(&new_wasm_hash)?;
    backend.update_contract_wasm(&new_wasm_hash)?;
    backend.extend_instance_ttl();
    backend.emit_upgraded(new_wasm_hash);
    Ok(())
}

pub const CFG_ACTION_UPGRADE: u32 = 4;

/// GOV-20: the quorum signs (wasm hash, rehearsed state commitment). A different artifact breaks
/// the signed digest (Auth); any change to authority, rails or policy since the rehearsal breaks the
/// commitment (Evidence). Existing holds and claims are untouched by the code swap.
pub fn exec_upgrade_bound<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    new_wasm_hash: BytesN<32>,
    rehearsed_state: BytesN<32>,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    if compute_state_commitment(backend)? != rehearsed_state {
        return Err(ContractError::Evidence);
    }
    let digest = upgrade_digest(backend, &new_wasm_hash, &rehearsed_state)?;
    cfg_quorum_check(backend, &digest)?;
    upgrade_inner(backend, new_wasm_hash)?;
    backend.bump_cfg_seq()?;
    Ok(())
}

/// The digest the admin quorum signs for `exec_upgrade_bound`.
pub fn upgrade_digest<B: PolicyBackend>(
    backend: &B,
    new_wasm_hash: &BytesN<32>,
    rehearsed_state: &BytesN<32>,
) -> Result<BytesN<32>, ContractError> {
    let mut buf = Bytes::new(backend.env());
    buf.extend_from_array(&new_wasm_hash.to_array());
    buf.extend_from_array(&rehearsed_state.to_array());
    let payload = backend.env().crypto().sha256(&buf).to_bytes();
    cfg_digest_for(backend, CFG_ACTION_UPGRADE, &payload)
}

pub fn exec_rollback<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    backend.check_resource_bounds(32, 64)?;

    let prev = backend.get_prev_wasm()?.ok_or(ContractError::State)?;
    if is_zero_b32(&prev) {
        return Err(ContractError::State);
    }
    // Older code may lack the quorum rules, so going back needs the same consent as an upgrade.
    let payload = Bytes::from_array(backend.env(), &prev.to_array());
    consume_quorum(backend, CFG_ACTION_ROLLBACK, &payload)?;

    backend.set_active_wasm(&prev)?;
    backend.set_prev_wasm(None)?;
    backend.update_contract_wasm(&prev)?;
    backend.extend_instance_ttl();
    backend.emit_rolled_back(prev);
    Ok(())
}

pub fn exec_set_rails<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    rails: RailSlots,
) -> Result<(), ContractError> {
    let admins = backend.get_admins()?;
    if !admins.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;

    let wired = rails.wired(backend.env());
    validate_unique_set(&wired, 1, 3, ContractError::Route)?;
    let operators = backend.get_operators()?;
    ensure_disjoint(&admins, &wired, ContractError::Auth)?;
    ensure_disjoint(&operators, &wired, ContractError::Auth)?;
    ensure_disjoint(&backend.get_guardians()?, &wired, ContractError::Auth)?;
    if wired.contains(backend.current_contract_address()) {
        return Err(ContractError::Route);
    }

    let est_bytes = wired.len().saturating_mul(64).saturating_add(64);
    backend.check_resource_bounds(32, est_bytes)?;

    let payload = rails.clone().to_xdr(backend.env());
    consume_quorum(backend, CFG_ACTION_SET_RAILS, &payload)?;
    backend.set_rails(&rails)?;
    backend.bump_rails_rev()?;
    backend.extend_instance_ttl();
    backend.emit_rails_updated(wired.len());
    Ok(())
}

pub fn exec_dispatch<B: PolicyBackend>(
    backend: &mut B,
    operator: Address,
    intent: BoundIntent,
) -> Result<(), ContractError> {
    dispatch_inner(backend, operator, intent, None)
}

/// v2: verifies the `ORBITRA/INTENT/2` digest and that the stored hold tail is byte-equal.
pub fn exec_dispatch_v2<B: PolicyBackend>(
    backend: &mut B,
    operator: Address,
    intent: BoundIntent,
    tail: IntentV2Tail,
) -> Result<(), ContractError> {
    dispatch_inner(backend, operator, intent, Some(&tail))
}

fn dispatch_inner<B: PolicyBackend>(
    backend: &mut B,
    operator: Address,
    intent: BoundIntent,
    tail: Option<&IntentV2Tail>,
) -> Result<(), ContractError> {
    if !backend.get_operators()?.contains(&operator) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&operator)?;

    let asset_key_bytes = 24u32.saturating_add(intent.source_asset.len());
    backend.check_resource_bounds(asset_key_bytes, estimate_intent_bytes(&intent))?;

    if backend.is_paused()?
        || route_is_paused(backend, intent.route)?
        || asset_is_paused(backend, &intent.source_asset)?
    {
        return Err(ContractError::Paused);
    }

    let current = backend.get_current_version()?;
    if current == 0 || intent.version != current || backend.is_revoked(current)? {
        return Err(ContractError::Version);
    }
    let rules = backend.get_policy(current)?.ok_or(ContractError::Version)?;
    let expected_policy_hash = backend
        .get_policy_hash(current)?
        .ok_or(ContractError::Version)?;
    if intent.policy_hash != expected_policy_hash {
        return Err(ContractError::Evidence);
    }

    validate_intent_with_backend(backend, &intent, &rules)?;

    let digest = match tail {
        None => compute_intent_digest(backend.env(), &intent)?,
        Some(t) => compute_intent_digest_v2(backend.env(), &intent, t)?,
    };
    if backend.get_outcome(&digest)? != OUTCOME_HELD {
        return Err(ContractError::State);
    }
    let hold = backend.get_hold(&digest)?.ok_or(ContractError::State)?;
    if hold != intent {
        return Err(ContractError::Evidence);
    }
    if let Some(t) = tail {
        if backend.get_hold_v2(&digest)?.as_ref() != Some(t) {
            return Err(ContractError::Evidence);
        }
        let rev = backend.rails_rev()?;
        validate_tail(&intent, t, backend.ledger_timestamp(), rev)?;
    }
    // GOV-09: a rail swap after approval/hold voids dispatch. Legacy holds (no recorded revision) fail closed once any swap happened.
    let cur_rev = backend.rails_rev()?;
    match backend.get_hold_rails_rev(&digest)? {
        Some(rev) if rev == cur_rev => {}
        None if cur_rev == 0 => {}
        _ => return Err(ContractError::Route),
    }

    let now = backend.ledger_timestamp();
    if now < rules.start || now >= rules.end {
        return Err(ContractError::Expired);
    }
    if intent.deadline < now || intent.deadline > rules.end {
        return Err(ContractError::Expired);
    }
    let day = now / SECONDS_PER_DAY;
    let next_midnight = (day + 1)
        .checked_mul(SECONDS_PER_DAY)
        .ok_or(ContractError::Expired)?;
    if intent.deadline > next_midnight {
        return Err(ContractError::Expired);
    }

    validate_proposer_and_grant_with_backend(backend, &intent, now)?;

    let mut valid_approvals: u32 = 0;
    let admins = backend.get_admins()?;
    for approver in rules.approvers.iter() {
        if approver == intent.proposer || !admins.contains(&approver) {
            continue;
        }
        if let Some(until) = backend.get_approval(&digest, &approver)? {
            if until == intent.deadline && until >= now {
                valid_approvals = valid_approvals.saturating_add(1);
            }
        }
    }
    // GOV-16: recheck against what has actually been spent in the window.
    let cumulative = roll_sum(&backend.get_roll_log()?, now)?
        .checked_add(intent.gross)
        .ok_or(ContractError::Budget)?;
    if valid_approvals < required_approvals(backend, rules.threshold, cumulative)? {
        return Err(ContractError::Approval);
    }

    let rails = backend.get_rails()?;
    let rail = resolve_rail(&rails, intent.route)?;
    if rail == backend.current_contract_address() {
        return Err(ContractError::Provider);
    }

    if intent.gross > rules.per_intent {
        return Err(ContractError::Budget);
    }
    let asset = intent.source_asset.clone();
    let held = backend.get_held(&asset)?;
    let new_held = held.checked_sub(intent.gross).ok_or(ContractError::State)?;
    if new_held < 0 {
        return Err(ContractError::State);
    }

    let used = backend.get_used(&asset, day)?;
    let new_used = used
        .checked_add(intent.gross)
        .ok_or(ContractError::Budget)?;
    if new_used
        .checked_add(new_held)
        .ok_or(ContractError::Budget)?
        > rules.daily
    {
        return Err(ContractError::Budget);
    }

    // GOV-12: with the rolling window on, dispatched spend in (now-86400, now] plus holds must fit.
    let roll_before = backend.get_roll_log()?;
    let mut roll_after = None;
    if backend.rolling_on()? {
        let spent = roll_sum(&roll_before, now)?;
        if spent
            .checked_add(intent.gross)
            .and_then(|v| v.checked_add(new_held))
            .ok_or(ContractError::Budget)?
            > rules.daily
        {
            return Err(ContractError::Budget);
        }
        let mut log = Vec::new(backend.env());
        for e in roll_before.iter() {
            if e.ts.saturating_add(ROLL_WINDOW_SECS) > now {
                log.push_back(e);
            }
        }
        if log.len() >= MAX_ROLL_ENTRIES {
            return Err(ContractError::Capacity);
        }
        log.push_back(RollEntry {
            ts: now,
            amount: intent.gross,
        });
        roll_after = Some(log);
    }

    // GOV-14: the hold already charged its groups; a cap lowered since then blocks dispatch.
    // A payee moved to a group this hold never charged also blocks.
    let payees = payee_groups(backend, &intent, tail)?;
    let charged = backend.get_hold_charges(&digest)?;
    if payees
        .iter()
        .any(|id| !charged.contains(payee_slot(backend, &id)))
    {
        return Err(ContractError::Recipient);
    }
    let payer = &intent.proposer;
    let check = payee_check(backend, &payees, 0);
    or_exception(backend, check, &digest, payer, SOFT_PAYEE_CAP)?;
    let committed = intent
        .gross
        .checked_add(new_held)
        .ok_or(ContractError::Budget)?;
    for rule in [SOFT_WEEKLY, SOFT_MONTHLY] {
        let check = calendar_check(backend, &asset, now, committed, rule);
        or_exception(backend, check, &digest, payer, rule)?;
    }

    let lifetime = backend.get_lifetime(&asset)?;
    let new_lifetime = lifetime
        .checked_add(intent.gross)
        .ok_or(ContractError::Budget)?;
    if new_lifetime
        .checked_add(new_held)
        .ok_or(ContractError::Budget)?
        > rules.exposure
    {
        return Err(ContractError::Budget);
    }

    // Commit state prior to external rail call (CEI), and roll back explicitly
    // on provider failure so hostless simulation harnesses stay atomic too.
    backend.remove_hold(&digest)?;
    backend.set_outcome(&digest, OUTCOME_DISPATCHED)?;
    backend.set_held(&asset, new_held)?;
    backend.set_used(&asset, day, new_used)?;
    backend.set_lifetime(&asset, new_lifetime)?;
    if let Some(log) = &roll_after {
        backend.set_roll_log(log)?;
    }

    if let Err(err) = backend.dispatch_rail(&rail, &operator, &intent) {
        let _ = backend.set_hold(&digest, &intent);
        let _ = backend.set_outcome(&digest, OUTCOME_HELD);
        let _ = backend.set_held(&asset, held);
        let _ = backend.set_used(&asset, day, used);
        let _ = backend.set_lifetime(&asset, lifetime);
        if roll_after.is_some() {
            let _ = backend.set_roll_log(&roll_before);
        }
        return Err(err);
    }

    backend.extend_nonce_ttl(&intent.nonce)?;
    backend.extend_instance_ttl();
    backend.emit_dispatched(digest, intent.route, intent.gross);
    Ok(())
}

pub fn resolve_rail(rails: &RailSlots, route: u32) -> Result<Address, ContractError> {
    let slot = match route {
        ROUTE_CCTP_OUT => &rails.cctp,
        ROUTE_OFT_OUT => &rails.oft,
        ROUTE_ITS_OUT => &rails.its,
        _ => return Err(ContractError::Route),
    };
    slot.clone().ok_or(ContractError::Route)
}
