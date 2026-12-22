#![no_std]

pub mod dispatch;
pub mod storage;

use crate::storage::{
    calendar_check, charge_hold, or_exception, payee_check, payee_groups, pool_check,
    release_charges, required_approvals, Limits, RuleException, SOFT_MONTHLY, SOFT_PAYEE_CAP,
    SOFT_WEEKLY,
};
use soroban_sdk::{contract, contractimpl, Address, Bytes, BytesN, Env, Vec};

use crate::storage::{
    asset_is_paused, compute_intent_digest, compute_intent_digest_v2, compute_policy_digest,
    ensure_disjoint, estimate_intent_bytes, estimate_rules_bytes, grant_release,
    grant_reserve_amount, is_zero_b32, route_is_paused, rules_loosen, set_grant_committed,
    validate_intent_with_backend, validate_proposer_and_grant_with_backend,
    validate_rules_with_admins, validate_tail, validate_unique_set, BoundIntent, ContractError,
    Grant, IntentV2Tail, PendingPolicy, PolicyBackend, RailSlots, Rules, SorobanBackend,
    StoredGrant, LOOSEN_DELAY_SECS, MAX_ADMINS, MAX_ASSET_BYTES, MAX_ATOMIC_I128, MAX_OPERATORS,
    OUTCOME_ABSENT, OUTCOME_HELD, OUTCOME_VOID, ROUTE_CCTP_OUT, ROUTE_ITS_OUT, ROUTE_OFT_OUT,
    SECONDS_PER_DAY,
};

#[contract]
pub struct TreasuryPolicy;

#[contractimpl]
impl TreasuryPolicy {
    pub fn __constructor(
        env: Env,
        admins: Vec<Address>,
        operators: Vec<Address>,
        epoch: BytesN<32>,
        rails: RailSlots,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_constructor(&mut backend, admins, operators, epoch, rails)
    }

    pub fn activate(
        env: Env,
        admin: Address,
        version: u32,
        rules: Rules,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_activate(&mut backend, admin, version, rules)
    }

    pub fn set_pause(env: Env, admin: Address, paused: bool) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_set_pause(&mut backend, admin, paused)
    }

    /// GOV-03: free capacity of a hold made unusable by a policy change; no authority needed.
    pub fn release_stale(env: Env, digest: BytesN<32>) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_release_stale(&mut backend, digest)
    }

    pub fn queue_policy(
        env: Env,
        admin: Address,
        version: u32,
        rules: Rules,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_queue_policy(&mut backend, admin, version, rules)
    }

    pub fn veto_pending(env: Env, admin: Address) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_veto_pending(&mut backend, admin)
    }

    pub fn cancel_pending(env: Env, admin: Address) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_cancel_pending(&mut backend, admin)
    }

    pub fn activate_pending(env: Env, admin: Address) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_activate_pending(&mut backend, admin)
    }

    /// Pending diff source for review: queued rules, activation time, veto flag.
    pub fn pending(env: Env) -> Option<PendingPolicy> {
        SorobanBackend::new(&env).get_pending().ok().flatten()
    }

    /// GOV-01: sign one critical-config digest as an admin.
    pub fn cfg_approve(
        env: Env,
        admin: Address,
        digest: BytesN<32>,
        until: u64,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_cfg_approve(&mut backend, admin, digest, until)
    }

    /// GOV-01: change the admin quorum threshold once the current quorum has signed the digest.
    pub fn set_cfg_threshold(
        env: Env,
        admin: Address,
        threshold: u32,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_set_cfg_threshold(&mut backend, admin, threshold)
    }

    pub fn set_guardians(
        env: Env,
        admin: Address,
        guardians: Vec<Address>,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_set_guardians(&mut backend, admin, guardians)
    }

    /// GOV-08: rotate the admin set with the current quorum's consent.
    pub fn rotate_admins(
        env: Env,
        caller: Address,
        new_admins: Vec<Address>,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_rotate_admins(&mut backend, caller, new_admins)
    }

    pub fn admins_version(env: Env) -> u32 {
        SorobanBackend::new(&env).admins_version().unwrap_or(0)
    }

    pub fn state_commitment(env: Env) -> Result<BytesN<32>, ContractError> {
        let mut backend = SorobanBackend::new(&env);
        storage::compute_state_commitment(&mut backend)
    }

    pub fn upgrade_bound(
        env: Env,
        admin: Address,
        new_wasm_hash: BytesN<32>,
        rehearsed_state: BytesN<32>,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_upgrade_bound(&mut backend, admin, new_wasm_hash, rehearsed_state)
    }

    /// GOV-14: replace the extra limits. Needs the admin quorum on `limits_digest`.
    pub fn set_limits(env: Env, admin: Address, limits: Limits) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_set_limits(&mut backend, admin, limits)
    }

    pub fn limits(env: Env) -> Result<Option<Limits>, ContractError> {
        SorobanBackend::new(&env).get_limits()
    }

    /// GOV-18: an admin reviews a waiver of one soft rule for one intent digest.
    pub fn approve_exception(
        env: Env,
        reviewer: Address,
        digest: BytesN<32>,
        rule: u32,
        until: u64,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_approve_exception(&mut backend, reviewer, digest, rule, until)
    }

    pub fn exception(env: Env, digest: BytesN<32>) -> Result<Option<RuleException>, ContractError> {
        SorobanBackend::new(&env).get_exception(&digest)
    }

    /// Amount held plus dispatched to one payee group.
    pub fn payee_committed(env: Env, id: BytesN<32>) -> Result<i128, ContractError> {
        storage::payee_committed(&SorobanBackend::new(&env), &id)
    }

    /// GOV-11/15: define or resize a shared budget pool (department or delegate parent cap).
    pub fn set_pool(
        env: Env,
        admin: Address,
        id: BytesN<32>,
        cap: i128,
        members: Vec<Address>,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_set_pool(&mut backend, admin, id, cap, members)
    }

    /// (cap, committed, remaining) of one pool.
    pub fn pool_status(env: Env, id: BytesN<32>) -> Result<(i128, i128, i128), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        storage::pool_status(&mut backend, &id)
    }

    /// GOV-12: toggle the rolling 24h spend window.
    pub fn set_rolling(env: Env, admin: Address, on: bool) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_set_rolling(&mut backend, admin, on)
    }

    pub fn pause_asset(env: Env, caller: Address, asset: Bytes) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_pause_asset(&mut backend, caller, asset)
    }

    pub fn unpause_asset(env: Env, admin: Address, asset: Bytes) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_unpause_asset(&mut backend, admin, asset)
    }

    pub fn pause_route(env: Env, caller: Address, route: u32) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_pause_route(&mut backend, caller, route)
    }

    pub fn unpause_route(env: Env, admin: Address, route: u32) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_unpause_route(&mut backend, admin, route)
    }

    pub fn route_pause_mask(env: Env) -> u32 {
        SorobanBackend::new(&env).route_pause_mask().unwrap_or(0)
    }

    pub fn revoke(env: Env, admin: Address, version: u32) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_revoke(&mut backend, admin, version)
    }

    pub fn delegate(env: Env, admin: Address, grant: Grant) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_delegate(&mut backend, admin, grant)
    }

    pub fn remove(env: Env, admin: Address, grant_id: BytesN<32>) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_remove(&mut backend, admin, grant_id)
    }

    pub fn pin_wasm(
        env: Env,
        admin: Address,
        current_wasm_hash: BytesN<32>,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_pin_wasm(&mut backend, admin, current_wasm_hash)
    }

    pub fn upgrade(
        env: Env,
        admin: Address,
        new_wasm_hash: BytesN<32>,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_upgrade(&mut backend, admin, new_wasm_hash)
    }

    pub fn rollback(env: Env, admin: Address) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_rollback(&mut backend, admin)
    }

    pub fn approve(
        env: Env,
        admin: Address,
        intent: BoundIntent,
        until: u64,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_approve(&mut backend, admin, intent, until)
    }

    pub fn approve_funding(
        env: Env,
        admin: Address,
        digest: BytesN<32>,
        until: u64,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_approve_funding(&mut backend, admin, digest, until)
    }

    pub fn reserve(env: Env, operator: Address, intent: BoundIntent) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_reserve(&mut backend, operator, intent)
    }

    pub fn dispatch(env: Env, operator: Address, intent: BoundIntent) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_dispatch(&mut backend, operator, intent)
    }

    pub fn approve_v2(
        env: Env,
        admin: Address,
        intent: BoundIntent,
        tail: IntentV2Tail,
        until: u64,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_approve_v2(&mut backend, admin, intent, tail, until)
    }

    pub fn reserve_v2(
        env: Env,
        operator: Address,
        intent: BoundIntent,
        tail: IntentV2Tail,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_reserve_v2(&mut backend, operator, intent, tail)
    }

    pub fn dispatch_v2(
        env: Env,
        operator: Address,
        intent: BoundIntent,
        tail: IntentV2Tail,
    ) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_dispatch_v2(&mut backend, operator, intent, tail)
    }

    pub fn void(env: Env, admin: Address, digest: BytesN<32>) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_void(&mut backend, admin, digest)
    }

    pub fn expire(env: Env, digest: BytesN<32>) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        exec_expire(&mut backend, digest)
    }

    pub fn policy(env: Env, version: u32) -> Result<Rules, ContractError> {
        let backend = SorobanBackend::new(&env);
        exec_policy(&backend, version)
    }

    pub fn outcome(env: Env, digest: BytesN<32>) -> Result<u32, ContractError> {
        let backend = SorobanBackend::new(&env);
        exec_outcome(&backend, digest)
    }

    pub fn budget(env: Env, asset: Bytes, day: u64) -> Result<(i128, i128, i128), ContractError> {
        let backend = SorobanBackend::new(&env);
        exec_budget(&backend, asset, day)
    }

    pub fn active_wasm(env: Env) -> Option<BytesN<32>> {
        storage::get_active_wasm(&env)
    }

    pub fn prev_wasm(env: Env) -> Option<BytesN<32>> {
        storage::get_prev_wasm(&env)
    }

    pub fn set_rails(env: Env, admin: Address, rails: RailSlots) -> Result<(), ContractError> {
        let mut backend = SorobanBackend::new(&env);
        dispatch::exec_set_rails(&mut backend, admin, rails)
    }

    pub fn rails(env: Env) -> RailSlots {
        storage::get_rails(&env)
    }
}

pub fn exec_constructor<B: PolicyBackend>(
    backend: &mut B,
    admins: Vec<Address>,
    operators: Vec<Address>,
    epoch: BytesN<32>,
    rails: RailSlots,
) -> Result<(), ContractError> {
    validate_unique_set(&admins, 1, MAX_ADMINS, ContractError::Auth)?;
    validate_unique_set(&operators, 1, MAX_OPERATORS, ContractError::Auth)?;
    let wired = rails.wired(backend.env());
    validate_unique_set(&wired, 1, 3, ContractError::Route)?;
    ensure_disjoint(&admins, &operators, ContractError::Auth)?;
    ensure_disjoint(&admins, &wired, ContractError::Auth)?;
    ensure_disjoint(&operators, &wired, ContractError::Auth)?;

    let first_admin = admins.get(0).ok_or(ContractError::Auth)?;
    backend.require_auth(&first_admin)?;

    let est_bytes = (admins.len() + operators.len() + wired.len())
        .saturating_mul(64)
        .saturating_add(64);
    backend.check_resource_bounds(32, est_bytes)?;

    backend.set_admins(&admins)?;
    backend.set_operators(&operators)?;
    backend.set_epoch(&epoch)?;
    backend.set_rails(&rails)?;
    backend.set_current_version(0)?;
    backend.set_paused(false)?;
    backend.extend_instance_ttl();

    backend.emit_initialized(epoch);
    Ok(())
}

pub fn exec_activate<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    version: u32,
    rules: Rules,
) -> Result<(), ContractError> {
    let admins = backend.get_admins()?;
    if !admins.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;

    backend.check_resource_bounds(40, estimate_rules_bytes(&rules))?;

    validate_rules_with_admins(&rules, &admins)?;

    // GOV-02, D-074: a loosening change arrives only through queue_policy and its delay, whatever
    // the quorum threshold. An unreadable current policy counts as loosening, and so does replacing a
    // revoked one, or a single admin could undo a revocation.
    let current = backend.get_current_version()?;
    if current > 0 && backend.is_revoked(current)? {
        return Err(ContractError::State);
    }
    if current > 0
        && backend
            .peek_policy(current)?
            .is_none_or(|old| rules_loosen(&old, &rules))
    {
        return Err(ContractError::State);
    }
    activate_core(backend, &admins, version, &rules)
}

fn activate_core<B: PolicyBackend>(
    backend: &mut B,
    admins: &Vec<Address>,
    version: u32,
    rules: &Rules,
) -> Result<(), ContractError> {
    let current = backend.get_current_version()?;
    let expected = current.checked_add(1).ok_or(ContractError::Version)?;
    if version != expected || backend.has_policy(version)? {
        return Err(ContractError::Version);
    }

    validate_rules_with_admins(rules, admins)?;

    let epoch = backend.get_epoch()?;
    let treasury = backend.current_contract_address();
    let digest = compute_policy_digest(backend.env(), &epoch, &treasury, version, rules);

    backend.set_policy(version, rules)?;
    backend.set_policy_hash(version, &digest)?;
    backend.set_revoked(version, false)?;
    backend.set_current_version(version)?;
    backend.extend_instance_ttl();

    backend.emit_activated(version, digest);
    Ok(())
}

pub const CFG_ACTION_ACTIVATE_POLICY: u32 = 2;

/// GOV-02: queue the next policy version. Loosening (including mixed changes) waits 86400s.
pub fn exec_queue_policy<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    version: u32,
    rules: Rules,
) -> Result<(), ContractError> {
    let admins = backend.get_admins()?;
    if !admins.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    backend.check_resource_bounds(40, estimate_rules_bytes(&rules))?;
    if backend.get_pending()?.is_some() {
        return Err(ContractError::State);
    }
    let current = backend.get_current_version()?;
    if Some(version) != current.checked_add(1) || backend.has_policy(version)? {
        return Err(ContractError::Version);
    }
    validate_rules_with_admins(&rules, &admins)?;
    let loosening = match backend.peek_policy(current)? {
        Some(old) => rules_loosen(&old, &rules) || backend.is_revoked(current)?,
        None => current > 0,
    };
    let now = backend.ledger_timestamp();
    let digest = compute_policy_digest(
        backend.env(),
        &backend.get_epoch()?,
        &backend.current_contract_address(),
        version,
        &rules,
    );
    let not_before = if loosening {
        now.saturating_add(LOOSEN_DELAY_SECS)
    } else {
        now
    };
    backend.set_pending(Some(&PendingPolicy {
        version,
        rules,
        digest,
        queued_at: now,
        not_before,
        loosening,
        vetoed: false,
    }))?;
    backend.extend_instance_ttl();
    Ok(())
}

/// Any admin may veto the pending policy; it then cannot activate until cancelled and re-queued.
pub fn exec_veto_pending<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    let mut p = backend.get_pending()?.ok_or(ContractError::State)?;
    p.vetoed = true;
    backend.set_pending(Some(&p))?;
    backend.extend_instance_ttl();
    Ok(())
}

pub fn exec_cancel_pending<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    backend.get_pending()?.ok_or(ContractError::State)?;
    backend.set_pending(None)?;
    backend.extend_instance_ttl();
    Ok(())
}

/// Activate the queued policy once its delay has elapsed, it is not vetoed, and the admin quorum
/// signed the activation digest for this exact policy.
pub fn exec_activate_pending<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
) -> Result<(), ContractError> {
    let admins = backend.get_admins()?;
    if !admins.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;
    let p = backend.get_pending()?.ok_or(ContractError::State)?;
    if p.vetoed || backend.ledger_timestamp() < p.not_before {
        return Err(ContractError::State);
    }
    let digest = crate::dispatch::cfg_digest_for(backend, CFG_ACTION_ACTIVATE_POLICY, &p.digest)?;
    crate::dispatch::cfg_quorum_check(backend, &digest)?;
    activate_core(backend, &admins, p.version, &p.rules)?;
    backend.set_pending(None)?;
    backend.bump_cfg_seq()?;
    Ok(())
}

pub fn exec_delegate<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    grant: Grant,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;

    backend.check_resource_bounds(44, 160u32.saturating_add(grant.asset.len()))?;

    if backend.is_paused()?
        || route_is_paused(backend, grant.route)?
        || asset_is_paused(backend, &grant.asset)?
    {
        return Err(ContractError::Paused);
    }
    if is_zero_b32(&grant.id) {
        return Err(ContractError::State);
    }
    if backend.has_grant(&grant.id)? {
        return Err(ContractError::Replay);
    }
    if backend.get_admins()?.contains(&grant.agent)
        || backend.get_operators()?.contains(&grant.agent)
        || backend.get_guardians()?.contains(&grant.agent)
        || grant.agent == backend.current_contract_address()
    {
        return Err(ContractError::Auth);
    }
    if grant.route != ROUTE_CCTP_OUT && grant.route != ROUTE_OFT_OUT && grant.route != ROUTE_ITS_OUT
    {
        return Err(ContractError::Route);
    }
    if grant.asset.is_empty() || grant.asset.len() > MAX_ASSET_BYTES {
        return Err(ContractError::Route);
    }
    if grant.cap <= 0 || grant.cap > MAX_ATOMIC_I128 {
        return Err(ContractError::Amount);
    }
    if grant.until <= backend.ledger_timestamp() {
        return Err(ContractError::Expired);
    }

    let grant_id = grant.id.clone();
    backend.set_grant(
        &grant_id,
        &StoredGrant {
            grant,
            revoked: false,
        },
    )?;
    backend.extend_instance_ttl();

    backend.emit_delegated(grant_id);
    Ok(())
}

pub fn exec_approve<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    intent: BoundIntent,
    until: u64,
) -> Result<(), ContractError> {
    approve_inner(backend, admin, intent, until, None)
}

/// v2: approval is keyed by the `ORBITRA/INTENT/2` digest, so any altered fee, payee, leg,
/// quote or route commitment needs fresh approvals.
pub fn exec_approve_v2<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    intent: BoundIntent,
    tail: IntentV2Tail,
    until: u64,
) -> Result<(), ContractError> {
    approve_inner(backend, admin, intent, until, Some(&tail))
}

fn bound_digest<B: PolicyBackend>(
    backend: &B,
    intent: &BoundIntent,
    tail: Option<&IntentV2Tail>,
) -> Result<BytesN<32>, ContractError> {
    match tail {
        None => compute_intent_digest(backend.env(), intent),
        Some(t) => compute_intent_digest_v2(backend.env(), intent, t),
    }
}

fn approve_inner<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    intent: BoundIntent,
    until: u64,
    tail: Option<&IntentV2Tail>,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;

    backend.check_resource_bounds(112, estimate_intent_bytes(&intent))?;

    if backend.is_paused()?
        || route_is_paused(backend, intent.route)?
        || asset_is_paused(backend, &intent.source_asset)?
    {
        return Err(ContractError::Paused);
    }
    if admin == intent.proposer {
        return Err(ContractError::Auth);
    }
    if until != intent.deadline {
        return Err(ContractError::State);
    }

    let current = backend.get_current_version()?;
    if current == 0 || intent.version != current || backend.is_revoked(current)? {
        return Err(ContractError::Version);
    }
    let rules = backend.get_policy(current)?.ok_or(ContractError::Version)?;
    if !rules.approvers.contains(&admin) {
        return Err(ContractError::Auth);
    }

    let expected_policy_hash = backend
        .get_policy_hash(current)?
        .ok_or(ContractError::Version)?;
    if intent.policy_hash != expected_policy_hash {
        return Err(ContractError::Evidence);
    }

    validate_intent_with_backend(backend, &intent, &rules)?;

    payee_groups(backend, &intent, tail)?;

    let digest = bound_digest(backend, &intent, tail)?;
    if backend.has_nonce(&intent.nonce)?
        || backend.get_outcome(&digest)? != OUTCOME_ABSENT
        || backend.has_funding_used(&digest)?
        || backend.has_approval(&digest, &admin)?
    {
        return Err(ContractError::Replay);
    }

    let now = backend.ledger_timestamp();
    if until <= now || now < rules.start || now >= rules.end || intent.deadline > rules.end {
        return Err(ContractError::Expired);
    }

    if let Some(t) = tail {
        let rev = backend.rails_rev()?;
        validate_tail(&intent, t, now, rev)?;
    }
    validate_proposer_and_grant_with_backend(backend, &intent, now)?;

    // GOV-09: every approval of one digest is for the same rail set; a swap needs a new intent.
    let rev = backend.rails_rev()?;
    match backend.get_hold_rails_rev(&digest)? {
        None => backend.set_hold_rails_rev(&digest, rev)?,
        Some(approved) if approved == rev => {}
        Some(_) => return Err(ContractError::Route),
    }
    backend.set_approval(&digest, &admin, until)?;
    backend.extend_instance_ttl();

    backend.emit_approved(digest, admin, until);
    Ok(())
}

pub fn exec_approve_funding<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    digest: BytesN<32>,
    until: u64,
) -> Result<(), ContractError> {
    if !backend.get_admins()?.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;

    backend.check_resource_bounds(112, 128)?;

    // D-074: the digest is opaque, so any route or asset pause blocks funding approval.
    if backend.is_paused()?
        || backend.route_pause_mask()? != 0
        || !backend.get_paused_assets()?.is_empty()
    {
        return Err(ContractError::Paused);
    }
    if is_zero_b32(&digest) {
        return Err(ContractError::Evidence);
    }
    if until <= backend.ledger_timestamp() {
        return Err(ContractError::Expired);
    }
    if backend.has_funding_used(&digest)?
        || backend.has_funding_approval(&digest, &admin)?
        || backend.get_outcome(&digest)? != OUTCOME_ABSENT
    {
        return Err(ContractError::Replay);
    }

    backend.set_funding_approval(&digest, &admin, until)?;
    backend.set_funding_used(&digest, true)?;
    backend.extend_instance_ttl();

    backend.emit_funding_approved(digest, admin, until);
    Ok(())
}

pub fn exec_reserve<B: PolicyBackend>(
    backend: &mut B,
    operator: Address,
    intent: BoundIntent,
) -> Result<(), ContractError> {
    reserve_inner(backend, operator, intent, None)
}

pub fn exec_reserve_v2<B: PolicyBackend>(
    backend: &mut B,
    operator: Address,
    intent: BoundIntent,
    tail: IntentV2Tail,
) -> Result<(), ContractError> {
    reserve_inner(backend, operator, intent, Some(&tail))
}

fn reserve_inner<B: PolicyBackend>(
    backend: &mut B,
    operator: Address,
    intent: BoundIntent,
    tail: Option<&IntentV2Tail>,
) -> Result<(), ContractError> {
    if !backend.get_operators()?.contains(&operator) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&operator)?;
    // The proposer decides whose approval, pool and grant count, so it must sign too. The host
    // rejects a second require_auth for one address in one call.
    if intent.proposer != operator {
        backend.require_auth(&intent.proposer)?;
    }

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

    let digest = bound_digest(backend, &intent, tail)?;
    if backend.has_nonce(&intent.nonce)?
        || backend.get_outcome(&digest)? != OUTCOME_ABSENT
        || backend.has_funding_used(&digest)?
    {
        return Err(ContractError::Replay);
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

    if let Some(t) = tail {
        let rev = backend.rails_rev()?;
        validate_tail(&intent, t, now, rev)?;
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
    if valid_approvals < rules.threshold {
        return Err(ContractError::Approval);
    }
    // GOV-16: count every hold, so splitting one payment does not avoid the larger quorum.
    let cumulative = storage::roll_sum(&backend.get_roll_log()?, now)?
        .checked_add(backend.get_held(&intent.source_asset)?)
        .and_then(|v| v.checked_add(intent.gross))
        .ok_or(ContractError::Budget)?;
    if valid_approvals < required_approvals(backend, rules.threshold, cumulative)? {
        return Err(ContractError::Approval);
    }

    if backend.get_hold_rails_rev(&digest)? != Some(backend.rails_rev()?) {
        return Err(ContractError::Route);
    }

    if intent.gross > rules.per_intent {
        return Err(ContractError::Budget);
    }
    let used = backend.get_used(&intent.source_asset, day)?;
    let held = backend.get_held(&intent.source_asset)?;
    let lifetime = backend.get_lifetime(&intent.source_asset)?;
    let new_held = held
        .checked_add(intent.gross)
        .ok_or(ContractError::Budget)?;
    let new_daily = used.checked_add(new_held).ok_or(ContractError::Budget)?;
    if new_daily > rules.daily {
        return Err(ContractError::Budget);
    }
    // GOV-12: rolling 24h window counts dispatched spend in (now-86400, now] plus every active hold once.
    if backend.rolling_on()? {
        let log = backend.get_roll_log()?;
        // Every hold needs a log slot at dispatch; refuse here rather than strand it there.
        let live = log
            .iter()
            .filter(|e| e.ts.saturating_add(storage::ROLL_WINDOW_SECS) > now)
            .count() as u32;
        if live.saturating_add(backend.hold_count()?) >= storage::MAX_ROLL_ENTRIES {
            return Err(ContractError::Capacity);
        }
        let spent = storage::roll_sum(&log, now)?;
        if spent.checked_add(new_held).ok_or(ContractError::Budget)? > rules.daily {
            return Err(ContractError::Budget);
        }
    }
    let new_lifetime = lifetime
        .checked_add(new_held)
        .ok_or(ContractError::Budget)?;
    if new_lifetime > rules.exposure {
        return Err(ContractError::Budget);
    }

    let grant_next = grant_reserve_amount(backend, &intent)?;
    let pool = pool_check(backend, &intent)?;
    let payees = payee_groups(backend, &intent, tail)?;
    let payer = intent.proposer.clone();
    let check = payee_check(backend, &payees, intent.gross);
    or_exception(backend, check, &digest, &payer, SOFT_PAYEE_CAP)?;
    for rule in [SOFT_WEEKLY, SOFT_MONTHLY] {
        let check = calendar_check(backend, &intent.source_asset, now, new_held, rule);
        or_exception(backend, check, &digest, &payer, rule)?;
    }

    let gross = intent.gross;
    let asset = intent.source_asset.clone();
    let nonce = intent.nonce.clone();
    if let Some(next) = grant_next {
        set_grant_committed(backend, &intent.grant_id, next)?;
    }
    charge_hold(backend, &digest, pool, &payees, gross)?;
    backend.set_hold(&digest, &intent)?;
    if let Some(t) = tail {
        backend.set_hold_v2(&digest, t)?;
    }
    backend.set_nonce(&nonce, &digest)?;
    backend.set_outcome(&digest, OUTCOME_HELD)?;
    backend.set_held(&asset, new_held)?;
    backend.extend_instance_ttl();

    backend.emit_held(digest, gross);
    Ok(())
}

pub fn exec_void<B: PolicyBackend>(
    backend: &mut B,
    admin: Address,
    digest: BytesN<32>,
) -> Result<(), ContractError> {
    let admins = backend.get_admins()?;
    if !admins.contains(&admin) {
        return Err(ContractError::Auth);
    }
    backend.require_auth(&admin)?;

    backend.check_resource_bounds(64, 128)?;

    let status = backend.get_outcome(&digest)?;
    if status == OUTCOME_HELD {
        let hold = backend.get_hold(&digest)?.ok_or(ContractError::State)?;
        let held = backend.get_held(&hold.source_asset)?;
        let new_held = held.checked_sub(hold.gross).ok_or(ContractError::State)?;
        grant_release(backend, &hold)?;
        release_charges(backend, &digest, hold.gross)?;
        backend.remove_hold(&digest)?;
        backend.set_held(&hold.source_asset, new_held)?;
        backend.extend_nonce_ttl(&hold.nonce)?;
        backend.set_outcome(&digest, OUTCOME_VOID)?;
        backend.extend_instance_ttl();

        backend.emit_voided(digest);
        return Ok(());
    }

    if status == OUTCOME_ABSENT {
        let mut has_any_approval = backend.get_approval(&digest, &admin)?.is_some();
        if !has_any_approval {
            for a in admins.iter() {
                if backend.get_approval(&digest, &a)?.is_some() {
                    has_any_approval = true;
                    break;
                }
            }
        }
        if !has_any_approval {
            return Err(ContractError::State);
        }
        backend.set_outcome(&digest, OUTCOME_VOID)?;
        backend.extend_instance_ttl();
        backend.emit_voided(digest);
        return Ok(());
    }

    Err(ContractError::State)
}

/// GOV-03: after a policy change anyone may release a hold that can no longer dispatch (bound to
/// a superseded version, or above the current per-intent ceiling). Only the hold's reserved
/// capacity is freed; funding approvals and used-funding records are untouched.
pub fn exec_release_stale<B: PolicyBackend>(
    backend: &mut B,
    digest: BytesN<32>,
) -> Result<(), ContractError> {
    backend.check_resource_bounds(64, 128)?;
    if backend.get_outcome(&digest)? != OUTCOME_HELD {
        return Err(ContractError::State);
    }
    let hold = backend.get_hold(&digest)?.ok_or(ContractError::State)?;
    let current = backend.get_current_version()?;
    let over_ceiling = match backend.peek_policy(current)? {
        Some(r) => hold.gross > r.per_intent,
        None => true,
    };
    if hold.version == current && !over_ceiling {
        return Err(ContractError::State);
    }
    let new_held = backend
        .get_held(&hold.source_asset)?
        .checked_sub(hold.gross)
        .ok_or(ContractError::State)?;
    grant_release(backend, &hold)?;
    release_charges(backend, &digest, hold.gross)?;
    backend.remove_hold(&digest)?;
    backend.set_held(&hold.source_asset, new_held)?;
    backend.extend_nonce_ttl(&hold.nonce)?;
    backend.set_outcome(&digest, OUTCOME_VOID)?;
    backend.extend_instance_ttl();
    backend.emit_released(digest);
    Ok(())
}

pub fn exec_expire<B: PolicyBackend>(
    backend: &mut B,
    digest: BytesN<32>,
) -> Result<(), ContractError> {
    backend.check_resource_bounds(64, 128)?;

    let status = backend.get_outcome(&digest)?;
    if status != OUTCOME_HELD {
        return Err(ContractError::State);
    }
    let hold = backend.get_hold(&digest)?.ok_or(ContractError::State)?;
    let now = backend.ledger_timestamp();
    if now <= hold.deadline {
        return Err(ContractError::State);
    }
    let held = backend.get_held(&hold.source_asset)?;
    let new_held = held.checked_sub(hold.gross).ok_or(ContractError::State)?;
    grant_release(backend, &hold)?;
    release_charges(backend, &digest, hold.gross)?;
    backend.remove_hold(&digest)?;
    backend.set_held(&hold.source_asset, new_held)?;
    backend.extend_nonce_ttl(&hold.nonce)?;
    backend.set_outcome(&digest, OUTCOME_VOID)?;
    backend.extend_instance_ttl();

    backend.emit_released(digest);
    Ok(())
}

pub fn exec_policy<B: PolicyBackend>(backend: &B, version: u32) -> Result<Rules, ContractError> {
    backend.peek_policy(version)?.ok_or(ContractError::Version)
}

pub fn exec_outcome<B: PolicyBackend>(
    backend: &B,
    digest: BytesN<32>,
) -> Result<u32, ContractError> {
    backend.peek_outcome(&digest)
}

pub fn exec_budget<B: PolicyBackend>(
    backend: &B,
    asset: Bytes,
    day: u64,
) -> Result<(i128, i128, i128), ContractError> {
    Ok((
        backend.peek_used(&asset, day)?,
        backend.peek_held(&asset)?,
        backend.peek_lifetime(&asset)?,
    ))
}

#[cfg(test)]
#[path = "../../../../tests/e01/E01-B.rs"]
mod e01_b_tests;

#[cfg(test)]
#[path = "../../../../tests/e01/E01-C.rs"]
mod e01_c_tests;

#[cfg(test)]
#[path = "../../../../tests/e01/E01-H.rs"]
mod e01_host_tests;
