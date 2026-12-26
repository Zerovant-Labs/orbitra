use super::*;

const ORG_ID: &str = "00000000-0000-4000-8000-000000000001";
const TREASURY_ID: &str = "00000000-0000-4000-8000-000000000001";
const ACCOUNT_ID: &str = "00000000-0000-4000-8000-000000000001";
const DEST_ACCOUNT_ID: &str = "00000000-0000-4000-8000-000000000009";
const POLICY_ID: &str = "00000000-0000-4000-8000-000000000001";
const DELEGATION_ID: &str = "00000000-0000-4000-8000-000000000001";
const AGENT_USER_ID: &str = "00000000-0000-4000-8000-000000000001";
const QUOTE_ID: &str = "00000000-0000-4000-8000-000000000001";
const HASH_ONE: &str = "0x0000000000000000000000000000000000000000000000000000000000000001";
const STELLAR_TREASURY: &str = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4";
const STELLAR_WALLET: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const SEPOLIA_BENEFICIARY: &str = "0x1212121212121212121212121212121212121212";
const STELLAR_USDC: &str =
    "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
const SEPOLIA_USDC: &str = "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";
const STELLAR_ORBLZ: &str = "runtime:ORBLZ:SAC";
const SEPOLIA_ORBLZ: &str = "runtime:ORBLZ:OFT";
const STELLAR_ORBAX: &str = "runtime:ORBAX:ITS";
const SEPOLIA_ORBAX: &str = "runtime:ORBAX:ITS_EVM";
const STELLAR_XLM: &str = "stellar:testnet/native/XLM";

fn cctp_fixture_bundle() -> (PlanRequest, PlannerSnapshot, Quote) {
    let request = PlanRequest {
        delegation_id: DELEGATION_ID.to_owned(),
        account_id: ACCOUNT_ID.to_owned(),
        beneficiary: SEPOLIA_BENEFICIARY.to_owned(),
        target: "1000000".to_owned(),
    };
    let snapshot = PlannerSnapshot {
        now: "2026-12-18T12:00:30Z".to_owned(),
        treasury: Treasury {
            id: TREASURY_ID.to_owned(),
            org_id: ORG_ID.to_owned(),
            name: "Fixture".to_owned(),
            contract: STELLAR_TREASURY.to_owned(),
            epoch: HASH_ONE.to_owned(),
            paused: false,
            created_at: "2026-12-18T12:00:00Z".to_owned(),
        },
        policy: PolicyVersion {
            id: POLICY_ID.to_owned(),
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            version: 1,
            rules: Rules {
                start: "2026-12-18T12:00:00Z".to_owned(),
                end: "2026-12-19T12:00:00Z".to_owned(),
                asset: STELLAR_USDC.to_owned(),
                routes: vec![RouteId::CctpStellarSepoliaUsdcV1],
                beneficiaries: vec![SEPOLIA_BENEFICIARY.to_owned()],
                actions: vec![Action::ReferenceDeposit],
                per_intent: "30000000".to_owned(),
                daily: "40000000".to_owned(),
                exposure: "60000000".to_owned(),
                fee_cap: "100000".to_owned(),
                native_cap: "5000000".to_owned(),
                minimum: "990000".to_owned(),
                threshold: 1,
                approvers: vec![STELLAR_WALLET.to_owned()],
            },
            digest: HASH_ONE.to_owned(),
            state: PolicyState::Active,
        },
        delegation: Delegation {
            id: DELEGATION_ID.to_owned(),
            org_id: ORG_ID.to_owned(),
            treasury_id: TREASURY_ID.to_owned(),
            user_id: AGENT_USER_ID.to_owned(),
            route: RouteId::CctpStellarSepoliaUsdcV1,
            asset: STELLAR_USDC.to_owned(),
            cap: "10000000".to_owned(),
            expires_at: "2026-12-18T12:10:00Z".to_owned(),
            revoked: false,
        },
        agent: Some(User {
            id: AGENT_USER_ID.to_owned(),
            org_id: ORG_ID.to_owned(),
            wallet: STELLAR_WALLET.to_owned(),
            role: Role::Agent,
            enabled: true,
        }),
        route_capability: RouteCapability {
            route: RouteId::CctpStellarSepoliaUsdcV1,
            source: NetworkId::StellarTestnet,
            destination: NetworkId::Eip15511155111,
            asset: STELLAR_USDC.to_owned(),
            destination_asset: SEPOLIA_USDC.to_owned(),
            actions: vec![Action::ReferenceDeposit],
            evidence: EvidenceLevel::DocVerified,
            available: true,
            reason: "Local fixture enabled".to_owned(),
            checked_at: "2026-12-18T12:00:00Z".to_owned(),
        },
        source_balance: Balance {
            observation: BalanceObservation {
                id: "00000000-0000-4000-8000-000000000001".to_owned(),
                org_id: ORG_ID.to_owned(),
                treasury_id: TREASURY_ID.to_owned(),
                account_id: ACCOUNT_ID.to_owned(),
                asset: STELLAR_USDC.to_owned(),
                height: "10000000".to_owned(),
                block_hash: HASH_ONE.to_owned(),
                observed: "10000000".to_owned(),
                observed_at: "2026-12-18T12:00:00Z".to_owned(),
            },
            available: "10000000".to_owned(),
            held: "0".to_owned(),
            in_flight: "0".to_owned(),
            received: "0".to_owned(),
            stale: false,
        },
        destination_balance: Balance {
            observation: BalanceObservation {
                id: "00000000-0000-4000-8000-000000000002".to_owned(),
                org_id: ORG_ID.to_owned(),
                treasury_id: TREASURY_ID.to_owned(),
                account_id: DEST_ACCOUNT_ID.to_owned(),
                asset: SEPOLIA_USDC.to_owned(),
                height: "7000000".to_owned(),
                block_hash: HASH_ONE.to_owned(),
                observed: "0".to_owned(),
                observed_at: "2026-12-18T12:00:00Z".to_owned(),
            },
            available: "0".to_owned(),
            held: "0".to_owned(),
            in_flight: "0".to_owned(),
            received: "0".to_owned(),
            stale: false,
        },
        committed_inbound: "0".to_owned(),
        used_today: "0".to_owned(),
        held: "0".to_owned(),
        lifetime_dispatched: "0".to_owned(),
        native_balance_available: "5000000".to_owned(),
        existing_proposals: Vec::new(),
    };
    let quote = Quote {
        capacity: None,
        id: QUOTE_ID.to_owned(),
        org_id: ORG_ID.to_owned(),
        treasury_id: TREASURY_ID.to_owned(),
        account_id: ACCOUNT_ID.to_owned(),
        route: RouteId::CctpStellarSepoliaUsdcV1,
        asset: STELLAR_USDC.to_owned(),
        gross: "10000000".to_owned(),
        beneficiary: SEPOLIA_BENEFICIARY.to_owned(),
        action: Action::ReferenceDeposit,
        destination_asset: SEPOLIA_USDC.to_owned(),
        fee: "50000".to_owned(),
        fee_cap: "60000".to_owned(),
        native_asset: STELLAR_XLM.to_owned(),
        native_cap: "5000000".to_owned(),
        minimum: "994000".to_owned(),
        expires_at: "2026-12-18T12:02:00Z".to_owned(),
        snapshot: HASH_ONE.to_owned(),
    };
    (request, snapshot, quote)
}

#[test]
fn t_026_rfc3339_and_deterministic_snapshot_hash() {
    // NIST FIPS 180-4 SHA-256 vectors
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );

    assert_eq!(parse_rfc3339_utc("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(format_rfc3339_utc(0), "1970-01-01T00:00:00Z");

    let leap = parse_rfc3339_utc("2024-02-29T23:59:59Z").expect("valid leap day");
    assert_eq!(format_rfc3339_utc(leap), "2024-02-29T23:59:59Z");
    assert_eq!(parse_rfc3339_utc("2025-02-29T00:00:00Z"), None);
    assert_eq!(parse_rfc3339_utc("2026-12-18T12:00:00+00:00"), None);

    let (req, mut snap1, _) = cctp_fixture_bundle();
    let h1 = compute_snapshot_hash(&req, &snap1);
    snap1.now = "2026-12-18T12:00:45Z".to_owned();
    let h2 = compute_snapshot_hash(&req, &snap1);
    assert_eq!(h1, h2, "snapshot hash must not depend on wall-clock now");
    assert!(h1.starts_with("0x") && h1.len() == 66);
}

#[test]
fn t_026_bounded_deficit_cctp_7_to_6_matches_http_fixture() {
    let http_json = include_str!("../../spec/fixtures/http.json");
    assert!(http_json.contains("\"route\": \"cctp-stellar-sepolia-usdc-v1\""));
    assert!(http_json.contains("\"gross\": \"10000000\""));
    assert!(http_json.contains("\"fee\": \"50000\""));
    assert!(http_json.contains("\"minimum\": \"994000\""));

    let (req, snap, quote) = cctp_fixture_bundle();
    let eval = Planner::evaluate_plan(req.clone(), snap.clone(), quote.clone())
        .expect("fixture plan must succeed");

    assert!(eval.requires_human_approval);
    assert!(!eval.deduplicated);
    assert_eq!(eval.observed_destination, "0");
    assert_eq!(eval.target, "1000000");
    assert_eq!(eval.deficit, "1000000");
    assert_eq!(eval.gross, "10000000");
    assert_eq!(eval.estimated_net, "995000");
    assert_eq!(eval.fee_currency, "USDC");
    assert_eq!(eval.native_fee_currency, "XLM");
    assert_eq!(eval.lease_expires_at, "2026-12-18T12:01:00Z");

    let prop = Planner::propose(req, snap, quote).expect("propose must match evaluate_plan");
    assert_eq!(prop, eval.proposal);
    assert!(prop.reason.len() <= 256);
    assert!(prop.reason.contains("observed=0"));
    assert!(prop.reason.contains("target=1000000"));
    assert!(prop.reason.contains("deficit=1000000"));
    assert!(prop.reason.contains("gross=10000000"));
    assert!(prop.reason.contains("estimated_net=995000"));
    assert!(prop.reason.contains("fee_currency=USDC/XLM"));
    assert!(prop.reason.contains("requires_human_approval=true"));
}

#[test]
fn t_026_bounded_by_minimum_of_all_five_caps_and_rejects_dust() {
    let (mut req, mut snap, mut quote) = cctp_fixture_bundle();
    req.target = "5000000".to_owned();
    snap.source_balance.available = "10000005".to_owned();
    snap.delegation.cap = "30000000".to_owned();
    snap.policy.rules.per_intent = "30000000".to_owned();
    snap.policy.rules.daily = "40000000".to_owned();
    snap.used_today = "31000000".to_owned();
    // remaining_daily = 9_000_000 (smaller than available 10_000_000, delegation 30M, per_intent 30M)
    quote.gross = "9000000".to_owned();
    quote.minimum = "894000".to_owned();
    quote.fee = "50000".to_owned();
    quote.fee_cap = "60000".to_owned();
    snap.policy.rules.minimum = "800000".to_owned();

    let eval = Planner::evaluate_plan(req.clone(), snap.clone(), quote.clone())
        .expect("remaining_daily bound should apply");
    assert_eq!(eval.gross, "9000000");

    // Now test remaining_exposure binding
    snap.used_today = "0".to_owned();
    snap.lifetime_dispatched = "52000000".to_owned();
    // remaining_exposure = 60M - 52M = 8M
    quote.gross = "8000000".to_owned();
    quote.minimum = "794000".to_owned();
    snap.policy.rules.minimum = "700000".to_owned();
    let eval2 = Planner::evaluate_plan(req.clone(), snap.clone(), quote.clone())
        .expect("remaining_exposure bound should apply");
    assert_eq!(eval2.gross, "8000000");

    // Available balance with 7th-digit dust reduces cleanly to representable amount
    snap.lifetime_dispatched = "0".to_owned();
    snap.source_balance.available = "10000005".to_owned();
    quote.gross = "10000000".to_owned();
    quote.minimum = "994000".to_owned();
    let eval3 = Planner::evaluate_plan(req.clone(), snap.clone(), quote.clone())
        .expect("available balance should floor to representable 10_000_000");
    assert_eq!(eval3.gross, "10000000");

    // Quote with 7th-digit dust MUST be rejected as INVALID_AMOUNT
    let mut dust_quote = quote.clone();
    dust_quote.gross = "10000001".to_owned();
    let err = Planner::propose(req, snap, dust_quote).expect_err("dust quote must fail");
    assert_eq!(err.http_status, 422);
    assert_eq!(err.code, ErrorCode::InvalidAmount);
}

#[test]
fn t_026_its_6_to_6_precision_oft_u64_and_inbound_rejected() {
    let (mut req, mut snap, mut quote) = cctp_fixture_bundle();
    // ITS 6->6 route
    snap.delegation.route = RouteId::ItsStellarSepoliaOrbaxV1;
    snap.delegation.asset = STELLAR_ORBAX.to_owned();
    snap.policy.rules.asset = STELLAR_ORBAX.to_owned();
    snap.policy.rules.routes = vec![RouteId::ItsStellarSepoliaOrbaxV1];
    snap.policy.rules.actions = vec![Action::Transfer];
    snap.policy.rules.fee_cap = "0".to_owned();
    snap.policy.rules.minimum = "500000".to_owned();
    snap.route_capability.route = RouteId::ItsStellarSepoliaOrbaxV1;
    snap.route_capability.asset = STELLAR_ORBAX.to_owned();
    snap.route_capability.destination_asset = SEPOLIA_ORBAX.to_owned();
    snap.route_capability.actions = vec![Action::Transfer];
    snap.source_balance.observation.asset = STELLAR_ORBAX.to_owned();
    snap.destination_balance.observation.asset = SEPOLIA_ORBAX.to_owned();
    snap.destination_balance.observation.observed = "250000".to_owned();
    snap.committed_inbound = "150000".to_owned();
    req.target = "1000000".to_owned(); // deficit = 1_000_000 - 250_000 - 150_000 = 600_000

    quote.route = RouteId::ItsStellarSepoliaOrbaxV1;
    quote.asset = STELLAR_ORBAX.to_owned();
    quote.destination_asset = SEPOLIA_ORBAX.to_owned();
    quote.action = Action::Transfer;
    quote.gross = "600000".to_owned();
    quote.fee = "0".to_owned();
    quote.fee_cap = "0".to_owned();
    quote.minimum = "600000".to_owned();

    let eval = Planner::evaluate_plan(req.clone(), snap.clone(), quote.clone())
        .expect("ITS 6->6 bounded deficit must succeed");
    assert_eq!(eval.deficit, "600000");
    assert_eq!(eval.gross, "600000");
    assert_eq!(eval.estimated_net, "600000");

    // OFT shared u64 bound enforcement
    let (mut oft_req, mut oft_snap, mut oft_quote) = cctp_fixture_bundle();
    oft_snap.delegation.route = RouteId::OftStellarSepoliaOrblzV1;
    oft_snap.delegation.asset = STELLAR_ORBLZ.to_owned();
    oft_snap.delegation.cap = "200000000000000000000".to_owned();
    oft_snap.policy.rules.asset = STELLAR_ORBLZ.to_owned();
    oft_snap.policy.rules.routes = vec![RouteId::OftStellarSepoliaOrblzV1];
    oft_snap.policy.rules.actions = vec![Action::Transfer];
    oft_snap.policy.rules.per_intent = "200000000000000000000".to_owned();
    oft_snap.policy.rules.daily = "200000000000000000000".to_owned();
    oft_snap.policy.rules.exposure = "200000000000000000000".to_owned();
    oft_snap.policy.rules.fee_cap = "0".to_owned();
    oft_snap.source_balance.available = "200000000000000000000".to_owned();
    oft_snap.route_capability.route = RouteId::OftStellarSepoliaOrblzV1;
    oft_snap.route_capability.asset = STELLAR_ORBLZ.to_owned();
    oft_snap.route_capability.destination_asset = SEPOLIA_ORBLZ.to_owned();
    oft_snap.route_capability.actions = vec![Action::Transfer];
    oft_snap.source_balance.observation.asset = STELLAR_ORBLZ.to_owned();
    oft_snap.destination_balance.observation.asset = SEPOLIA_ORBLZ.to_owned();
    oft_req.target = "18446744073709551616".to_owned(); // u64::MAX + 1
    oft_quote.route = RouteId::OftStellarSepoliaOrblzV1;
    oft_quote.asset = STELLAR_ORBLZ.to_owned();
    oft_quote.destination_asset = SEPOLIA_ORBLZ.to_owned();
    oft_quote.action = Action::Transfer;
    oft_quote.gross = "184467440737095516160".to_owned();
    oft_quote.fee = "0".to_owned();
    oft_quote.fee_cap = "0".to_owned();
    oft_quote.minimum = "18446744073709551616".to_owned();

    let err = Planner::propose(oft_req, oft_snap, oft_quote)
        .expect_err("OFT > u64::MAX shared amount must fail");
    assert_eq!(err.code, ErrorCode::InvalidAmount);

    // Assisted inbound route rejected for agent delegation
    let (in_req, mut in_snap, mut in_quote) = cctp_fixture_bundle();
    in_snap.delegation.route = RouteId::CctpSepoliaStellarUsdcV1;
    in_snap.route_capability.route = RouteId::CctpSepoliaStellarUsdcV1;
    in_quote.route = RouteId::CctpSepoliaStellarUsdcV1;
    let err = Planner::propose(in_req, in_snap, in_quote)
        .expect_err("inbound funding route cannot use agent delegation");
    assert_eq!(err.code, ErrorCode::UnsupportedRoute);
}

#[test]
fn t_026_target_already_met_returns_policy_denied_no_action() {
    let (req, mut snap, quote) = cctp_fixture_bundle();
    snap.destination_balance.observation.observed = "1000000".to_owned();
    let err = Planner::propose(req.clone(), snap.clone(), quote.clone())
        .expect_err("target already met must deny");
    assert_eq!(err.http_status, 422);
    assert_eq!(err.code, ErrorCode::PolicyDenied);
    assert!(err.message.contains("target already met"));

    // Covered by committed inbound
    snap.destination_balance.observation.observed = "400000".to_owned();
    snap.committed_inbound = "600000".to_owned();
    let err2 = Planner::propose(req, snap, quote)
        .expect_err("target covered by committed inbound must deny");
    assert_eq!(err2.http_status, 422);
    assert_eq!(err2.code, ErrorCode::PolicyDenied);
}

#[test]
fn t_026_stale_observations_over_60s_and_stale_quote_rejected() {
    // 60s boundary succeeds
    let (req, mut snap, quote) = cctp_fixture_bundle();
    snap.now = "2026-12-18T12:01:00Z".to_owned();
    assert!(Planner::propose(req.clone(), snap.clone(), quote.clone()).is_ok());

    // 61s source observation fails with 409 STALE_QUOTE
    snap.now = "2026-12-18T12:01:01Z".to_owned();
    let err = Planner::propose(req.clone(), snap.clone(), quote.clone())
        .expect_err("61s source observation must fail");
    assert_eq!(err.http_status, 409);
    assert_eq!(err.code, ErrorCode::StaleQuote);

    // Fresh source, 61s destination observation fails
    snap.source_balance.observation.observed_at = "2026-12-18T12:00:30Z".to_owned();
    let err = Planner::propose(req.clone(), snap.clone(), quote.clone())
        .expect_err("61s destination observation must fail");
    assert_eq!(err.http_status, 409);
    assert_eq!(err.code, ErrorCode::StaleQuote);

    // Balance stale flag fails
    let (req2, mut snap2, quote2) = cctp_fixture_bundle();
    snap2.source_balance.stale = true;
    let err = Planner::propose(req2, snap2, quote2).expect_err("stale flag must fail");
    assert_eq!(err.code, ErrorCode::StaleQuote);

    // Expired quote fails with 409 STALE_QUOTE
    let (req3, mut snap3, quote3) = cctp_fixture_bundle();
    snap3.now = "2026-12-18T12:02:00Z".to_owned();
    snap3.source_balance.observation.observed_at = "2026-12-18T12:01:50Z".to_owned();
    snap3.destination_balance.observation.observed_at = "2026-12-18T12:01:50Z".to_owned();
    let err = Planner::propose(req3, snap3, quote3).expect_err("expired quote must fail");
    assert_eq!(err.http_status, 409);
    assert_eq!(err.code, ErrorCode::StaleQuote);
}

#[test]
fn t_026_revoked_expired_delegation_paused_treasury_and_fee_bounds_rejected() {
    // Revoked delegation
    let (req, mut snap, quote) = cctp_fixture_bundle();
    snap.delegation.revoked = true;
    let err = Planner::propose(req.clone(), snap, quote.clone()).expect_err("revoked must fail");
    assert_eq!(err.http_status, 422);
    assert_eq!(err.code, ErrorCode::PolicyDenied);

    // Expired delegation
    let (req, mut snap, quote) = cctp_fixture_bundle();
    snap.delegation.expires_at = "2026-12-18T12:00:30Z".to_owned();
    let err = Planner::propose(req.clone(), snap, quote.clone()).expect_err("expired must fail");
    assert_eq!(err.code, ErrorCode::PolicyDenied);

    // Disabled agent user
    let (req, mut snap, quote) = cctp_fixture_bundle();
    snap.agent.as_mut().unwrap().enabled = false;
    let err = Planner::propose(req.clone(), snap, quote.clone()).expect_err("disabled agent fails");
    assert_eq!(err.code, ErrorCode::PolicyDenied);

    // Paused treasury
    let (req, mut snap, quote) = cctp_fixture_bundle();
    snap.treasury.paused = true;
    let err =
        Planner::propose(req.clone(), snap, quote.clone()).expect_err("paused treasury fails");
    assert_eq!(err.code, ErrorCode::PolicyDenied);

    // Insufficient native balance
    let (req, mut snap, quote) = cctp_fixture_bundle();
    snap.native_balance_available = "4999999".to_owned();
    let err = Planner::propose(req.clone(), snap, quote.clone()).expect_err("missing native fee");
    assert_eq!(err.code, ErrorCode::PolicyDenied);

    // Quote minimum below policy minimum
    let (req, snap, mut quote) = cctp_fixture_bundle();
    quote.minimum = "989999".to_owned();
    let err = Planner::propose(req.clone(), snap, quote).expect_err("minimum < policy.minimum");
    assert_eq!(err.code, ErrorCode::PolicyDenied);

    // Quote feeCap above policy feeCap
    let (req, snap, mut quote) = cctp_fixture_bundle();
    quote.fee_cap = "110000".to_owned();
    let err = Planner::propose(req, snap, quote).expect_err("feeCap > policy.feeCap");
    assert_eq!(err.code, ErrorCode::PolicyDenied);
}

#[test]
fn t_026_cross_asset_mismatch_never_values_orblz_as_usdc() {
    let (req, mut snap, quote) = cctp_fixture_bundle();
    snap.source_balance.observation.asset = STELLAR_ORBLZ.to_owned();
    let err = Planner::propose(req, snap, quote)
        .expect_err("cross-asset ORBLZ vs USDC must fail with UNSUPPORTED_ROUTE");
    assert_eq!(err.http_status, 422);
    assert_eq!(err.code, ErrorCode::UnsupportedRoute);

    let (req, mut snap, quote) = cctp_fixture_bundle();
    snap.route_capability.available = false;
    let err = Planner::propose(req, snap, quote).expect_err("disabled route must fail");
    assert_eq!(err.http_status, 422);
    assert_eq!(err.code, ErrorCode::UnsupportedRoute);
}

#[test]
fn t_026_30s_per_delegation_lease_deduplicates_and_blocks_conflicting_requests() {
    let mut planner = Planner::new();
    let (req, mut snap, quote) = cctp_fixture_bundle();

    // T+0: initial proposal
    let first = planner
        .propose_with_lease(req.clone(), snap.clone(), quote.clone())
        .expect("initial proposal must succeed");
    assert!(!first.deduplicated);
    assert!(first.requires_human_approval);

    // T+15s: identical request/observations deduplicates within 30s lease
    snap.now = "2026-12-18T12:00:45Z".to_owned();
    let second = planner
        .propose_with_lease(req.clone(), snap.clone(), quote.clone())
        .expect("repeated identical call within 30s must deduplicate");
    assert!(second.deduplicated);
    assert_eq!(second.proposal, first.proposal);

    // T+20s: conflicting target on same delegation while lease active -> rejected
    let mut conflict_req = req.clone();
    conflict_req.target = "500000".to_owned();
    let mut conflict_quote = quote.clone();
    conflict_quote.gross = "5000000".to_owned();
    conflict_quote.minimum = "494000".to_owned();
    let mut conflict_snap = snap.clone();
    conflict_snap.policy.rules.minimum = "400000".to_owned();
    conflict_snap.now = "2026-12-18T12:00:50Z".to_owned();
    let err = planner
        .propose_with_lease(conflict_req, conflict_snap, conflict_quote)
        .expect_err("conflicting proposal during active 30s lease must fail");
    assert_eq!(err.code, ErrorCode::PolicyDenied);

    // T+30s: lease expired, fresh observations -> fresh proposal permitted
    snap.now = "2026-12-18T12:01:00Z".to_owned();
    let third = planner
        .propose_with_lease(req, snap, quote)
        .expect("new proposal after 30s lease expiry must succeed");
    assert!(!third.deduplicated);
    assert_eq!(third.proposal.snapshot, first.proposal.snapshot);
    assert_eq!(third.proposal.created_at, "2026-12-18T12:01:00Z");
}

#[test]
fn aud_24_persisted_proposal_keeps_the_lease_across_restart() {
    let (req, mut snap, quote) = cctp_fixture_bundle();
    let first = Planner::new()
        .propose_with_lease(req.clone(), snap.clone(), quote.clone())
        .expect("initial proposal");

    // Restart: a new planner knows only what the caller persisted.
    snap.existing_proposals.push(first.proposal.clone());
    snap.now = "2026-12-18T12:00:45Z".to_owned();
    let again = Planner::new()
        .propose_with_lease(req.clone(), snap.clone(), quote.clone())
        .expect("identical call deduplicates");
    assert!(again.deduplicated);
    assert_eq!(again.proposal, first.proposal);

    let mut conflict = snap;
    conflict.existing_proposals[0].snapshot = "0".repeat(64);
    let err = Planner::new()
        .propose_with_lease(req, conflict, quote)
        .expect_err("a different held proposal must block");
    assert_eq!(err.code, ErrorCode::PolicyDenied);
}

#[test]
fn aud_25_omitted_delegate_identity_is_denied() {
    let (req, mut snap, quote) = cctp_fixture_bundle();
    snap.agent = None;
    let err = Planner::propose(req, snap, quote).expect_err("agent identity is mandatory");
    assert_eq!(err.code, ErrorCode::PolicyDenied);
}
