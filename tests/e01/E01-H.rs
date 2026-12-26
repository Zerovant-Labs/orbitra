//! Policy contract, CCTP rail and a token contract on the real Soroban host, natively compiled.
//! Signatures are mocked per call, so authority the contracts grant each other is still checked.
//! The Circle messenger is a stub. The SDK enforces mainnet resource limits on every call.
// The contract macros expand the stub messenger into items that trip these lints.
#![allow(clippy::too_many_arguments, clippy::large_enum_variant)]
extern crate std;

use crate::dispatch::limits_digest;
use crate::storage::{
    compute_intent_digest, roll_sum, BoundIntent, ContractError, DataKey, Limits, PayeeGroup,
    PolicyBackend, RollEntry, Rules, SorobanBackend, ACTION_REFERENCE_DEPOSIT, OUTCOME_HELD,
    ROUTE_CCTP_OUT,
};
use crate::{TreasuryPolicy, TreasuryPolicyClient};
use orbitra_soroban_cctp::RailCctp;
use soroban_sdk::testutils::{Address as _, Ledger, MockAuth, MockAuthInvoke};
use soroban_sdk::token::{StellarAssetClient, TokenClient};
use soroban_sdk::{
    contract, contractimpl, symbol_short, Address, Bytes, BytesN, Env, IntoVal, Val, Vec,
};

const SOURCE: &[u8] = b"stellar:testnet/credit/USDC:ISSUER";
const DESTINATION: &[u8] = b"eip155:11155111/erc20/USDC";
/// 31 December 2026 12:00 UTC: the monthly check reads every day of a 31-day month.
const NOW: u64 = 20_818 * 86_400 + 43_200;
const FUNDS: i128 = 1_000_000;

#[contract]
struct StubMessenger;

#[contractimpl]
impl StubMessenger {
    pub fn set_burn_half(env: Env) {
        env.storage().instance().set(&symbol_short!("half"), &true);
    }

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
        hook_data: Bytes,
    ) {
        caller.require_auth();
        let half = env.storage().instance().has(&symbol_short!("half"));
        let taken = if half { amount / 2 } else { amount };
        TokenClient::new(&env, &burn_token).burn_from(
            &env.current_contract_address(),
            &caller,
            &taken,
        );
        env.storage()
            .instance()
            .set(&symbol_short!("hook"), &hook_data);
    }

    pub fn hook(env: Env) -> Bytes {
        env.storage()
            .instance()
            .get(&symbol_short!("hook"))
            .unwrap()
    }
}

struct Host {
    env: Env,
    policy: Address,
    token: Address,
    messenger: Address,
    rail: Address,
    admins: Vec<Address>,
    operator: Address,
    per_intent: i128,
}

impl Host {
    fn new() -> Self {
        Self::capped(FUNDS)
    }

    fn capped(per_intent: i128) -> Self {
        let env = Env::default();
        let network = env
            .crypto()
            .sha256(&Bytes::from_slice(&env, b"test network"));
        env.ledger().with_mut(|l| {
            l.timestamp = NOW;
            l.network_id = network.to_array();
        });
        let mut pair = [Address::generate(&env), Address::generate(&env)];
        pair.sort_by_key(|a| std::string::ToString::to_string(&a.to_string()));
        let admins = Vec::from_array(&env, pair);
        let operator = Address::generate(&env);
        let policy = Address::generate(&env);
        let token = env
            .register_stellar_asset_contract_v2(Address::generate(&env))
            .address();
        let messenger = env.register(StubMessenger, ());
        StellarAssetClient::new(&env, &token)
            .mock_all_auths()
            .mint(&policy, &FUNDS);
        env.set_auths(&[]);

        let hash = |b: &[u8]| env.crypto().sha256(&Bytes::from_slice(&env, b)).to_array();
        let mut config = [0u8; 196];
        config[0..4].copy_from_slice(&1u32.to_be_bytes());
        config[4..8].copy_from_slice(&1u32.to_be_bytes());
        config[8..12].copy_from_slice(&27u32.to_be_bytes());
        config[16..24].copy_from_slice(&11_155_111u64.to_be_bytes());
        config[24..28].copy_from_slice(&2_000u32.to_be_bytes());
        config[28..48].copy_from_slice(&[3; 20]);
        config[48..68].copy_from_slice(&[4; 20]);
        config[68..100].copy_from_slice(&[7; 32]);
        config[100..132].copy_from_slice(&network.to_array());
        config[132..164].copy_from_slice(&hash(SOURCE));
        config[164..196].copy_from_slice(&hash(DESTINATION));
        let rail = env.register(
            RailCctp,
            (
                policy.clone(),
                messenger.clone(),
                token.clone(),
                Bytes::from_array(&env, &config),
            ),
        );
        // The constructor needs the first admin; that signature is not under test here.
        env.mock_all_auths();
        env.register_at(
            &policy,
            TreasuryPolicy,
            (
                admins.clone(),
                Vec::from_array(&env, [operator.clone()]),
                BytesN::from_array(&env, &[7; 32]),
                crate::RailSlots {
                    cctp: Some(rail.clone()),
                    ..Default::default()
                },
            ),
        );
        env.set_auths(&[]);
        let host = Self {
            env,
            policy,
            token,
            messenger,
            rail,
            admins,
            operator,
            per_intent,
        };
        host.sign(
            &host.admin(0),
            "activate",
            (host.admin(0), 1u32, host.rules()),
        )
        .activate(&host.admin(0), &1, &host.rules());
        host
    }

    fn admin(&self, i: u32) -> Address {
        self.admins.get(i).unwrap()
    }

    /// A client carrying exactly one signature: `who` for this call on the policy, nothing nested.
    fn sign(
        &self,
        who: &Address,
        name: &str,
        args: impl IntoVal<Env, Vec<Val>>,
    ) -> TreasuryPolicyClient<'_> {
        self.env.mock_auths(&[MockAuth {
            address: who,
            invoke: &MockAuthInvoke {
                contract: &self.policy,
                fn_name: name,
                args: args.into_val(&self.env),
                sub_invokes: &[],
            },
        }]);
        TreasuryPolicyClient::new(&self.env, &self.policy)
    }

    fn rules(&self) -> Rules {
        let env = &self.env;
        Rules {
            start: 1,
            end: NOW + 10 * 86_400,
            asset: Bytes::from_slice(env, SOURCE),
            routes: Vec::from_array(env, [ROUTE_CCTP_OUT]),
            beneficiaries: Vec::from_array(env, [Bytes::from_array(env, &[5; 20])]),
            actions: Vec::from_array(env, [ACTION_REFERENCE_DEPOSIT]),
            per_intent: self.per_intent,
            daily: FUNDS,
            exposure: FUNDS,
            fee_cap: 100,
            native_cap: 100,
            minimum: 1,
            threshold: 2,
            approvers: self.admins.clone(),
        }
    }

    fn intent(&self, nonce: u8) -> BoundIntent {
        let env = &self.env;
        let zero = BytesN::from_array(env, &[0; 32]);
        let mut intent = BoundIntent {
            epoch: BytesN::from_array(env, &[7; 32]),
            org: BytesN::from_array(env, &[1; 16]),
            treasury: self.policy.clone(),
            network_hash: env.ledger().network_id(),
            version: 1,
            policy_hash: zero.clone(),
            proposer: self.operator.clone(),
            grant_id: zero,
            route: ROUTE_CCTP_OUT,
            chain_id: 11_155_111,
            source_asset: Bytes::from_slice(env, SOURCE),
            destination_asset: Bytes::from_slice(env, DESTINATION),
            gross: 1_000,
            beneficiary: BytesN::from_array(env, &[5; 20]),
            action: ACTION_REFERENCE_DEPOSIT,
            handler: BytesN::from_array(env, &[4; 20]),
            minimum: 90,
            fee_cap: 100,
            native_cap: 0,
            quote_hash: BytesN::from_array(env, &[8; 32]),
            nonce: BytesN::from_array(env, &[nonce; 32]),
            deadline: NOW + 3_600,
        };
        intent.policy_hash = crate::storage::compute_policy_digest(
            env,
            &intent.epoch,
            &self.policy,
            1,
            &self.rules(),
        );
        intent
    }

    fn approve(&self, admin: &Address, intent: &BoundIntent) {
        self.sign(
            admin,
            "approve",
            (admin.clone(), intent.clone(), intent.deadline),
        )
        .approve(admin, intent, &intent.deadline);
    }

    fn hold(&self, intent: &BoundIntent) {
        for admin in self.admins.iter() {
            self.approve(&admin, intent);
        }
        self.sign(
            &self.operator,
            "reserve",
            (self.operator.clone(), intent.clone()),
        )
        .reserve(&self.operator, intent);
    }

    fn dispatcher(&self, intent: &BoundIntent) -> TreasuryPolicyClient<'_> {
        self.sign(
            &self.operator,
            "dispatch",
            (self.operator.clone(), intent.clone()),
        )
    }

    fn balance(&self) -> i128 {
        TokenClient::new(&self.env, &self.token).balance(&self.policy)
    }

    fn allowance(&self) -> i128 {
        TokenClient::new(&self.env, &self.token).allowance(&self.policy, &self.messenger)
    }
}

#[test]
fn host_pre_upgrade_rail_list_fails_closed_until_set_rails() {
    let h = Host::new();
    let intent = h.intent(1);
    h.hold(&intent);
    h.env.as_contract(&h.policy, || {
        let old = Vec::from_array(&h.env, [h.rail.clone()]);
        h.env.storage().instance().set(&DataKey::Rails, &old);
    });
    let client = TreasuryPolicyClient::new(&h.env, &h.policy);
    assert_eq!(client.rails(), crate::RailSlots::default());
    let out = h.dispatcher(&intent).try_dispatch(&h.operator, &intent);
    assert_eq!(out, Err(Ok(ContractError::Route)));
    assert_eq!(h.balance(), FUNDS);
}

#[test]
fn host_missing_roll_log_is_seeded_from_the_day_counters() {
    let h = Host::new();
    let intent = h.intent(1);
    h.hold(&intent);
    h.dispatcher(&intent).dispatch(&h.operator, &intent);
    h.env.as_contract(&h.policy, || {
        h.env.storage().instance().remove(&DataKey::RollLog);
        let log = SorobanBackend::new(&h.env).get_roll_log().unwrap();
        assert_eq!(roll_sum(&log, NOW).unwrap(), 1_000);
    });
}

#[test]
fn host_reserve_refuses_a_hold_the_rolling_log_cannot_take() {
    let h = Host::new();
    h.env.as_contract(&h.policy, || {
        let entry = RollEntry {
            ts: NOW - 100,
            amount: 1,
        };
        let log = Vec::from_iter(&h.env, (0..127).map(|_| entry.clone()));
        SorobanBackend::new(&h.env).set_roll_log(&log).unwrap();
    });
    h.hold(&h.intent(1));
    let second = h.intent(2);
    for admin in h.admins.iter() {
        h.approve(&admin, &second);
    }
    let client = h.sign(&h.operator, "reserve", (h.operator.clone(), second.clone()));
    assert_eq!(
        client.try_reserve(&h.operator, &second),
        Err(Ok(ContractError::Capacity))
    );
}

#[test]
fn host_policy_to_burn_with_monthly_limit_on_day_31() {
    let h = Host::new();
    let mut alias = Bytes::from_array(&h.env, &[1]);
    alias.extend_from_array(&[5; 20]);
    let supplier = PayeeGroup {
        id: BytesN::from_array(&h.env, &[6; 32]),
        aliases: Vec::from_array(&h.env, [alias]),
    };
    let limits = Limits {
        payee_cap: 5_000,
        groups: Vec::from_array(&h.env, [supplier]),
        risk_at: 0,
        risk_quorum: 0,
        weekly: 5_000,
        monthly: 5_000,
    };
    let digest = h.env.as_contract(&h.policy, || {
        limits_digest(&SorobanBackend::new(&h.env), &limits).unwrap()
    });
    let admin = h.admin(0);
    let unapproved = h.sign(&admin, "set_limits", (admin.clone(), limits.clone()));
    assert_eq!(
        unapproved.try_set_limits(&admin, &limits),
        Err(Ok(ContractError::Auth))
    );
    let until = NOW + 60;
    h.sign(
        &admin,
        "cfg_approve",
        (admin.clone(), digest.clone(), until),
    )
    .cfg_approve(&admin, &digest, &until);
    h.sign(&h.admin(0), "set_limits", (h.admin(0), limits.clone()))
        .set_limits(&h.admin(0), &limits);

    let intent = h.intent(1);
    h.hold(&intent);
    assert_eq!(h.balance(), FUNDS);
    h.dispatcher(&intent).dispatch(&h.operator, &intent);
    let used = h.env.cost_estimate().resources();
    assert!(
        used.memory_read_entries <= 60 && used.write_entries <= 12,
        "{used:?}"
    );

    assert_eq!(h.balance(), FUNDS - 1_000);
    assert_eq!(h.allowance(), 0);
    let digest = compute_intent_digest(&h.env, &intent).unwrap();
    let hook = StubMessengerClient::new(&h.env, &h.messenger).hook();
    assert_eq!(hook.slice(4..36), digest.clone().into());

    let again = h.dispatcher(&intent).try_dispatch(&h.operator, &intent);
    assert_eq!(again, Err(Ok(ContractError::State)));
    assert_eq!(h.balance(), FUNDS - 1_000);
}

#[test]
fn host_missing_or_foreign_signature_is_refused() {
    let h = Host::new();
    let intent = h.intent(1);
    let client = TreasuryPolicyClient::new(&h.env, &h.policy);

    h.env.set_auths(&[]);
    assert!(client
        .try_approve(&h.admin(0), &intent, &intent.deadline)
        .is_err());

    // A signature over another amount does not carry over.
    let mut other = intent.clone();
    other.gross = 2_000;
    let wrong = h.sign(&h.admin(0), "approve", (h.admin(0), other, intent.deadline));
    assert!(wrong
        .try_approve(&h.admin(0), &intent, &intent.deadline)
        .is_err());

    // One of two required approvals.
    h.approve(&h.admin(0), &intent);
    let reserve = h.sign(&h.operator, "reserve", (h.operator.clone(), intent.clone()));
    assert_eq!(
        reserve.try_reserve(&h.operator, &intent),
        Err(Ok(ContractError::Approval))
    );

    h.approve(&h.admin(1), &intent);
    h.sign(&h.operator, "reserve", (h.operator.clone(), intent.clone()))
        .reserve(&h.operator, &intent);
    h.env.set_auths(&[]);
    assert!(client.try_dispatch(&h.operator, &intent).is_err());
    assert_eq!(h.balance(), FUNDS);
}

#[test]
fn host_short_burn_or_missing_funds_rolls_everything_back() {
    let h = Host::new();
    let intent = h.intent(1);
    let digest = compute_intent_digest(&h.env, &intent).unwrap();
    h.hold(&intent);
    let client = TreasuryPolicyClient::new(&h.env, &h.policy);
    let refused = |balance: i128| {
        let r = h.dispatcher(&intent).try_dispatch(&h.operator, &intent);
        assert_eq!(r, Err(Ok(ContractError::Provider)));
        assert_eq!((h.balance(), h.allowance()), (balance, 0));
        assert_eq!(client.outcome(&digest), OUTCOME_HELD);
        assert_eq!(client.budget(&intent.source_asset, &(NOW / 86_400)).0, 0);
    };

    // The policy account no longer holds the money.
    h.env.mock_all_auths();
    let sink = Address::generate(&h.env);
    TokenClient::new(&h.env, &h.token).transfer(&h.policy, &sink, &(FUNDS - 999));
    refused(999);

    StellarAssetClient::new(&h.env, &h.token)
        .mock_all_auths()
        .mint(&h.policy, &FUNDS);
    let messenger = StubMessengerClient::new(&h.env, &h.messenger);
    messenger.set_burn_half();
    refused(FUNDS + 999);
}

#[contract]
struct StubToken;

#[contractimpl]
impl StubToken {
    pub fn set(env: Env, balance: i128, refuse_reset: bool) {
        env.storage()
            .instance()
            .set(&symbol_short!("bal"), &balance);
        env.storage()
            .instance()
            .set(&symbol_short!("refuse"), &refuse_reset);
    }

    pub fn balance(env: Env, _id: Address) -> i128 {
        env.storage().instance().get(&symbol_short!("bal")).unwrap()
    }

    pub fn approve(env: Env, _from: Address, _spender: Address, amount: i128, _until: u32) {
        let refuse: bool = env
            .storage()
            .instance()
            .get(&symbol_short!("refuse"))
            .unwrap();
        assert!(amount != 0 || !refuse);
    }
}

/// A rail that reports success; it takes the money only when told to.
#[contract]
struct StubRail;

#[contractimpl]
impl StubRail {
    pub fn set(env: Env, token: Address, takes: bool) {
        env.storage()
            .instance()
            .set(&symbol_short!("token"), &token);
        env.storage()
            .instance()
            .set(&symbol_short!("takes"), &takes);
    }

    pub fn token(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&symbol_short!("token"))
            .unwrap()
    }

    pub fn provider(env: Env) -> Address {
        env.current_contract_address()
    }

    pub fn config(env: Env) -> Bytes {
        Bytes::from_array(&env, &[0; 196])
    }

    pub fn burn(env: Env, _treasury: Address, intent: BoundIntent) {
        if env
            .storage()
            .instance()
            .get(&symbol_short!("takes"))
            .unwrap()
        {
            let token = StubTokenClient::new(&env, &Self::token(env.clone()));
            token.set(&(FUNDS - intent.gross), &true);
        }
    }
}

#[test]
fn host_cctp_dispatch_needs_the_debit_and_the_allowance_reset() {
    for takes in [false, true] {
        let h = Host::new();
        let intent = h.intent(1);
        h.hold(&intent);
        h.env.register_at(&h.rail, StubRail, ());
        let token = h.env.register(StubToken, ());
        h.env.mock_all_auths();
        // takes=false: nothing is debited. takes=true: debited, then the reset to 0 fails.
        StubTokenClient::new(&h.env, &token).set(&FUNDS, &false);
        StubRailClient::new(&h.env, &h.rail).set(&token, &takes);
        let r = h.dispatcher(&intent).try_dispatch(&h.operator, &intent);
        assert_eq!(r, Err(Ok(ContractError::Provider)), "takes={takes}");
    }
}

// F3.1: nothing moves on a refusal, then a smaller quorum-approved payment burns once.
#[test]
fn host_refusals_move_nothing_then_a_quorum_approved_payment_burns() {
    let h = Host::capped(2_000);
    let client = TreasuryPolicyClient::new(&h.env, &h.policy);
    let reserve = |i: &BoundIntent| {
        h.sign(&h.operator, "reserve", (h.operator.clone(), i.clone()))
            .try_reserve(&h.operator, i)
    };
    let dispatch = |i: &BoundIntent| h.dispatcher(i).try_dispatch(&h.operator, i);
    let untouched = || {
        assert_eq!((h.balance(), h.allowance()), (FUNDS, 0));
        assert_eq!(client.budget(&h.rules().asset, &(NOW / 86_400)).0, 0);
    };

    // Over the per-payment cap: both admins may sign, the hold and the burn are still refused.
    let mut over_limit = h.intent(1);
    over_limit.gross = 2_010; // CCTP amounts step by 10.
    for admin in h.admins.iter() {
        h.approve(&admin, &over_limit);
    }
    assert_eq!(reserve(&over_limit), Err(Ok(ContractError::Budget)));
    assert_eq!(dispatch(&over_limit), Err(Ok(ContractError::State)));
    untouched();

    // A payee outside the allow list is refused before anyone can approve it.
    let mut wrong_payee = h.intent(2);
    wrong_payee.beneficiary = BytesN::from_array(&h.env, &[9; 20]);
    let admin = h.admin(0);
    let args = (admin.clone(), wrong_payee.clone(), wrong_payee.deadline);
    assert_eq!(
        h.sign(&admin, "approve", args)
            .try_approve(&admin, &wrong_payee, &wrong_payee.deadline),
        Err(Ok(ContractError::Recipient))
    );
    assert_eq!(reserve(&wrong_payee), Err(Ok(ContractError::Recipient)));
    assert_eq!(dispatch(&wrong_payee), Err(Ok(ContractError::Recipient)));
    untouched();

    // One of two approvals.
    let mut valid = h.intent(3);
    valid.gross = 1_500;
    h.approve(&admin, &valid);
    assert_eq!(reserve(&valid), Err(Ok(ContractError::Approval)));
    assert_eq!(dispatch(&valid), Err(Ok(ContractError::State)));
    untouched();

    h.approve(&h.admin(1), &valid);
    assert_eq!(reserve(&valid), Ok(Ok(())));
    h.dispatcher(&valid).dispatch(&h.operator, &valid);
    assert_eq!((h.balance(), h.allowance()), (FUNDS - 1_500, 0));
    let digest = compute_intent_digest(&h.env, &valid).unwrap();
    let hook = StubMessengerClient::new(&h.env, &h.messenger).hook();
    assert_eq!(hook.slice(4..36), digest.into());
}
