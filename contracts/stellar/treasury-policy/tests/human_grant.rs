//! AUD-14: a human (admin or operator) intent carries the all-zero grant id. Any other id must
//! name a registered grant, so the API must never derive a placeholder id for a human.
use orbitra_treasury_policy::storage::ContractError;
use orbitra_treasury_policy::storage::{
    compute_policy_digest, BoundIntent, RailSlots, Rules, ACTION_REFERENCE_DEPOSIT, ROUTE_CCTP_OUT,
};
use orbitra_treasury_policy::TreasuryPolicyClient;
use soroban_sdk::testutils::{Address as _, Ledger};
use soroban_sdk::{Address, Bytes, BytesN, Env, Vec};

const NOW: u64 = 1_800_000_000;

#[test]
fn human_intent_needs_the_zero_grant_id() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = NOW);
    let b32 = |v: u8| BytesN::from_array(&env, &[v; 32]);
    let admin = Address::generate(&env);
    let operator = Address::generate(&env);
    let admins = Vec::from_array(&env, [admin.clone()]);
    let rails = RailSlots {
        cctp: Some(Address::generate(&env)),
        oft: None,
        its: None,
    };
    let policy = env.register(
        orbitra_treasury_policy::TreasuryPolicy,
        (
            admins.clone(),
            Vec::from_array(&env, [operator.clone()]),
            b32(7),
            rails,
        ),
    );
    let client = TreasuryPolicyClient::new(&env, &policy);
    let asset = Bytes::from_slice(&env, b"asset");
    let rules = Rules {
        start: 1,
        end: NOW + 86_400,
        asset: asset.clone(),
        routes: Vec::from_array(&env, [ROUTE_CCTP_OUT]),
        beneficiaries: Vec::from_array(&env, [Bytes::from_slice(&env, &[5; 20])]),
        actions: Vec::from_array(&env, [ACTION_REFERENCE_DEPOSIT]),
        per_intent: 1_000,
        daily: 1_000,
        exposure: 1_000,
        fee_cap: 100,
        native_cap: 100,
        minimum: 1,
        threshold: 1,
        approvers: admins,
    };
    client.activate(&admin, &1, &rules);
    let mut intent = BoundIntent {
        epoch: b32(7),
        org: BytesN::from_array(&env, &[1; 16]),
        treasury: policy.clone(),
        network_hash: env.ledger().network_id(),
        version: 1,
        policy_hash: compute_policy_digest(&env, &b32(7), &policy, 1, &rules),
        proposer: operator.clone(),
        grant_id: b32(9),
        route: ROUTE_CCTP_OUT,
        chain_id: 11_155_111,
        source_asset: asset,
        destination_asset: Bytes::from_slice(&env, b"usdc"),
        gross: 500,
        beneficiary: BytesN::from_array(&env, &[5; 20]),
        action: ACTION_REFERENCE_DEPOSIT,
        handler: BytesN::from_array(&env, &[4; 20]),
        minimum: 1,
        fee_cap: 100,
        native_cap: 0,
        quote_hash: b32(8),
        nonce: b32(1),
        deadline: NOW + 60,
    };
    assert_eq!(
        client.try_approve(&admin, &intent, &intent.deadline),
        Err(Ok(ContractError::Approval))
    );
    intent.grant_id = b32(0);
    client.approve(&admin, &intent, &intent.deadline);
    client.reserve(&operator, &intent);
}
