//! Resource cost of the release WASM in worst-case policy state, against Stellar Mainnet
//! per-transaction limits. Needs the WASM, so it is ignored by default:
//!   stellar contract build
//!   cargo test -p orbitra-treasury-policy --test cost -- --ignored --nocapture
//! Limits: https://developers.stellar.org/docs/networks/resource-limits-fees
//! (table "Mainnet, 2026-12-03", read 2026-12-22).
//! Not covered: the real Circle messenger (stubbed, so its CPU and memory are not counted),
//! signature verification (auths are mocked), and the OFT and ITS rails.
#![allow(clippy::too_many_arguments)]

use orbitra_treasury_policy::dispatch::limits_digest;
use orbitra_treasury_policy::storage::{
    compute_policy_digest, BoundIntent, Grant, IntentV2Tail, LegV2, Limits, PayeeGroup,
    PolicyBackend, RailSlots, RollEntry, Rules, SorobanBackend, ACTION_REFERENCE_DEPOSIT,
    ACTION_TRANSFER, OUTCOME_DISPATCHED, ROUTE_CCTP_OUT,
};
use orbitra_treasury_policy::TreasuryPolicyClient;
use soroban_sdk::testutils::{Address as _, Ledger};
use soroban_sdk::token::{StellarAssetClient, TokenClient};
use soroban_sdk::xdr::{Limits as XdrLimits, WriteXdr};
use soroban_sdk::{contract, contractimpl, Address, Bytes, BytesN, Env, Vec};

const TX_INSTRUCTIONS: i64 = 400_000_000;
const TX_MEM_BYTES: i64 = 41_943_040;
const TX_FOOTPRINT_ENTRIES: u32 = 400;
const TX_DISK_READ_ENTRIES: u32 = 200;
const TX_DISK_READ_BYTES: u32 = 200_000;
const TX_WRITE_ENTRIES: u32 = 200;
const TX_WRITE_BYTES: u32 = 132_096;
const TX_EVENT_BYTES: u32 = 16_384;
const ENTRY_BYTES: usize = 65_536;
const WASM_BYTES: usize = 131_072;

/// 31 December 2026 12:00 UTC: the monthly check reads every day of a 31-day month.
const NOW: u64 = 20_818 * 86_400 + 43_200;
const FUNDS: i128 = 1_000_000;
const DESTINATION: &[u8] = b"eip155:11155111/erc20/USDC";

#[contract]
struct StubMessenger;

#[contractimpl]
impl StubMessenger {
    pub fn deposit_for_burn_with_hook(
        env: Env,
        caller: Address,
        amount: i128,
        _destination_domain: u32,
        _mint_recipient: BytesN<32>,
        burn_token: Address,
        _destination_caller: BytesN<32>,
        _max_fee: i128,
        _min_finality_threshold: u32,
        _hook_data: Bytes,
    ) {
        caller.require_auth();
        TokenClient::new(&env, &burn_token).burn_from(
            &env.current_contract_address(),
            &caller,
            &amount,
        );
    }
}

fn wasm(name: &str) -> std::vec::Vec<u8> {
    let path = format!(
        "{}/../../../target/wasm32v1-none/release/{name}.wasm",
        env!("CARGO_MANIFEST_DIR")
    );
    let code = std::fs::read(&path).expect("run `stellar contract build` first");
    println!("wasm {name}: {} / {WASM_BYTES} bytes", code.len());
    assert!(code.len() <= WASM_BYTES, "{name} WASM too large");
    code
}

/// Checks the last top-level invocation.
fn check(env: &Env, what: &str) {
    let r = env.cost_estimate().resources();
    let footprint = r.disk_read_entries + r.memory_read_entries + r.write_entries;
    println!(
        "{what}: instructions={} mem={} footprint={footprint} disk_read={}/{}B write={}/{}B events={}B",
        r.instructions,
        r.mem_bytes,
        r.disk_read_entries,
        r.disk_read_bytes,
        r.write_entries,
        r.write_bytes,
        r.contract_events_size_bytes,
    );
    assert!(r.instructions <= TX_INSTRUCTIONS, "{what}: instructions");
    assert!(r.mem_bytes <= TX_MEM_BYTES, "{what}: memory");
    assert!(footprint <= TX_FOOTPRINT_ENTRIES, "{what}: footprint");
    assert!(r.disk_read_entries <= TX_DISK_READ_ENTRIES, "{what}");
    assert!(r.disk_read_bytes <= TX_DISK_READ_BYTES, "{what}");
    assert!(r.write_entries <= TX_WRITE_ENTRIES, "{what}: writes");
    assert!(r.write_bytes <= TX_WRITE_BYTES, "{what}: write bytes");
    assert!(
        r.contract_events_size_bytes <= TX_EVENT_BYTES,
        "{what}: events"
    );
}

#[test]
#[ignore = "needs release WASM: stellar contract build"]
fn worst_case_resources_fit_mainnet_limits() {
    let policy_wasm = wasm("orbitra_treasury_policy");
    let cctp_wasm = wasm("orbitra_soroban_cctp");
    wasm("orbitra_soroban_layerzero");
    wasm("orbitra_soroban_axelar");

    let env = Env::default();
    // The SDK's built-in limits lag the network's; `check` asserts the current ones.
    env.cost_estimate().disable_resource_limits();
    env.cost_estimate().budget().reset_unlimited();
    env.mock_all_auths();
    let bytes = |b: &[u8]| Bytes::from_slice(&env, b);
    let b32 = |v: u8| BytesN::from_array(&env, &[v; 32]);
    let sha = |b: &[u8]| env.crypto().sha256(&bytes(b)).to_array();
    let network = sha(b"test network");
    env.ledger().with_mut(|l| {
        l.timestamp = NOW;
        l.network_id = network;
    });

    // Maximum sizes: 8 admins and approvers, 8 operators, 3 rails, 150-byte asset.
    let mut admin_list: std::vec::Vec<Address> = (0..8).map(|_| Address::generate(&env)).collect();
    admin_list.sort_by_key(|a| a.to_string().to_string());
    let admins = Vec::from_iter(&env, admin_list.iter().cloned());
    let operators = Vec::from_iter(&env, (0..8).map(|_| Address::generate(&env)));
    let operator = operators.get(7).unwrap();
    let agent = Address::generate(&env);
    let policy = Address::generate(&env);
    let source = [b'S'; 150];
    let token = env
        .register_stellar_asset_contract_v2(Address::generate(&env))
        .address();
    StellarAssetClient::new(&env, &token).mint(&policy, &FUNDS);
    let messenger = env.register(StubMessenger, ());

    let mut config = [0u8; 196];
    config[0..4].copy_from_slice(&1u32.to_be_bytes());
    config[4..8].copy_from_slice(&1u32.to_be_bytes());
    config[8..12].copy_from_slice(&27u32.to_be_bytes());
    config[16..24].copy_from_slice(&11_155_111u64.to_be_bytes());
    config[24..28].copy_from_slice(&2_000u32.to_be_bytes());
    config[28..48].copy_from_slice(&[3; 20]);
    config[48..68].copy_from_slice(&[4; 20]);
    config[68..100].copy_from_slice(&[7; 32]);
    config[100..132].copy_from_slice(&network);
    config[132..164].copy_from_slice(&sha(&source));
    config[164..196].copy_from_slice(&sha(DESTINATION));
    let rail = env.register(
        cctp_wasm.as_slice(),
        (
            policy.clone(),
            messenger,
            token.clone(),
            Bytes::from_array(&env, &config),
        ),
    );
    let rails = RailSlots {
        cctp: Some(rail),
        oft: Some(Address::generate(&env)),
        its: Some(Address::generate(&env)),
    };
    env.register_at(
        &policy,
        policy_wasm.as_slice(),
        (admins.clone(), operators.clone(), b32(7), rails),
    );
    let client = TreasuryPolicyClient::new(&env, &policy);
    let admin = admins.get(0).unwrap();

    let mut beneficiaries = Vec::from_array(&env, [bytes(&[5; 20])]);
    for i in 0..7u8 {
        beneficiaries.push_back(bytes(&[10 + i; 64]));
    }
    let rules = Rules {
        start: 1,
        end: NOW + 10 * 86_400,
        asset: bytes(&source),
        routes: Vec::from_array(&env, [1, 3, 4]),
        beneficiaries,
        actions: Vec::from_array(&env, [ACTION_TRANSFER, ACTION_REFERENCE_DEPOSIT]),
        per_intent: FUNDS,
        daily: FUNDS,
        exposure: FUNDS,
        fee_cap: 100,
        native_cap: 100,
        minimum: 1,
        threshold: 7,
        approvers: admins.clone(),
    };
    client.activate(&admin, &1, &rules);

    // 16 payee groups of 4 aliases; the leg pays the last alias of the last group.
    let alias = |g: u8, a: u8| {
        let mut b = bytes(&[1]);
        // The last alias of the last group is the intent beneficiary.
        let fill = if (g, a) == (15, 3) { 5 } else { 20 + g * 4 + a };
        b.extend_from_array(&[fill; 20]);
        b
    };
    let groups = Vec::from_iter(
        &env,
        (0..16u8).map(|g| PayeeGroup {
            id: b32(100 + g),
            aliases: Vec::from_iter(&env, (0..4).map(|a| alias(g, a))),
        }),
    );
    let limits = Limits {
        payee_cap: FUNDS,
        groups,
        risk_at: 1,
        risk_quorum: 8,
        weekly: FUNDS,
        monthly: FUNDS,
    };
    client.set_rolling(&admin, &true);
    let digest = env.as_contract(&policy, || {
        limits_digest(&SorobanBackend::new(&env), &limits).unwrap()
    });
    client.cfg_approve(&admin, &digest, &(NOW + 60));
    client.set_limits(&admin, &limits);

    // 8 pools of 8 members; the proposer is in the last one.
    for p in 0..8u8 {
        let mut members = Vec::from_iter(&env, (0..7).map(|_| Address::generate(&env)));
        members.push_back(if p == 7 {
            agent.clone()
        } else {
            Address::generate(&env)
        });
        client.set_pool(&admin, &b32(200 + p), &(FUNDS / 8), &members);
    }
    client.delegate(
        &admin,
        &Grant {
            id: b32(9),
            agent: agent.clone(),
            route: ROUTE_CCTP_OUT,
            asset: bytes(&source),
            cap: FUNDS,
            until: NOW + 86_400,
        },
    );

    // Spend on each of the month's 31 days and a full rolling log.
    env.as_contract(&policy, || {
        let mut backend = SorobanBackend::new(&env);
        let today = NOW / 86_400;
        for day in today - 30..=today {
            backend.set_used(&bytes(&source), day, 10).unwrap();
        }
        let log = Vec::from_iter(
            &env,
            (0..127).map(|_| RollEntry {
                ts: NOW - 100,
                amount: 10,
            }),
        );
        backend.set_roll_log(&log).unwrap();
    });

    let intent = BoundIntent {
        epoch: b32(7),
        org: BytesN::from_array(&env, &[1; 16]),
        treasury: policy.clone(),
        network_hash: env.ledger().network_id(),
        version: 1,
        policy_hash: compute_policy_digest(&env, &b32(7), &policy, 1, &rules),
        proposer: agent,
        grant_id: b32(9),
        route: ROUTE_CCTP_OUT,
        chain_id: 11_155_111,
        source_asset: bytes(&source),
        destination_asset: bytes(DESTINATION),
        gross: 1_000,
        beneficiary: BytesN::from_array(&env, &[5; 20]),
        action: ACTION_REFERENCE_DEPOSIT,
        handler: BytesN::from_array(&env, &[4; 20]),
        minimum: 90,
        fee_cap: 100,
        native_cap: 0,
        quote_hash: b32(8),
        nonce: b32(1),
        deadline: NOW + 3_600,
    };
    let tail = IntentV2Tail {
        policy_authority_epoch: 1,
        route_config_revision: 0,
        source_scale: 7,
        dest_scale: 6,
        vault_identity: b32(2),
        adapter_code_hash: b32(3),
        rule_snapshot: b32(4),
        obligation_commitment: b32(5),
        payee_version_digest: b32(6),
        quote_valid_until: NOW + 3_600,
        max_quote_age: 7_200,
        provider_fee_ceiling: 0,
        requested_sponsor_fee: 0,
        sponsor_ceiling: 0,
        sponsor_bps: 0,
        total_fee_bps: 0,
        fee_payer_commitment: b32(11),
        legs: Vec::from_array(
            &env,
            [LegV2 {
                position: 0,
                payee_version_digest: b32(6),
                network: bytes(b"eip155:11155111"),
                beneficiary: alias(15, 3),
                allocation_kind: 1,
                value: 500,
                minimum: 1,
                action: ACTION_REFERENCE_DEPOSIT,
                adapter_version_hash: b32(3),
            }],
        ),
    };

    for a in admins.iter() {
        client.approve_v2(&a, &intent, &tail, &intent.deadline);
    }
    check(&env, "approve_v2");
    client.reserve_v2(&operator, &intent, &tail);
    check(&env, "reserve_v2");
    client.dispatch_v2(&operator, &intent, &tail);
    check(&env, "dispatch_v2 (with CCTP burn)");

    let digest = env.as_contract(&policy, || {
        orbitra_treasury_policy::storage::compute_intent_digest_v2(&env, &intent, &tail).unwrap()
    });
    assert_eq!(client.outcome(&digest), OUTCOME_DISPATCHED);
    assert_eq!(
        TokenClient::new(&env, &token).balance(&policy),
        FUNDS - 1_000
    );

    client.activate(&admin, &2, &rules);
    check(&env, "activate (replacing a full policy)");

    let largest = env
        .to_ledger_snapshot()
        .ledger_entries
        .iter()
        .filter(|(_, (e, _))| !matches!(e.data, soroban_sdk::xdr::LedgerEntryData::ContractCode(_)))
        .map(|(_, (e, _))| e.to_xdr(XdrLimits::none()).unwrap().len())
        .max()
        .unwrap();
    println!("largest ledger entry: {largest} / {ENTRY_BYTES} bytes");
    assert!(largest <= ENTRY_BYTES, "ledger entry too large");
}
