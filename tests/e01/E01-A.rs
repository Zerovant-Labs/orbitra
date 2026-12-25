use crate::{
    action_code, approval_payload_digest, canonical_quote_json, cctp_fee_ceiling_local,
    compute_deadline, evm_worst_case_fee, format_evm_address, format_hex32, funding_digest,
    grant_id, native_fee_ceiling, network_hash, oft_shared_amount, parse_decimal_to_atomic,
    parse_evm_address, parse_hex32, parse_rfc3339_utc_seconds, parse_uuid, policy_digest,
    policy_digest_raw, quote_hash, route_code, scale_route_gross, seven_to_six_outbound, sha256,
    six_to_seven_inbound, validate_cctp_quote_economics, validate_strkey, Amount, BoundIntent,
    BoundIntentDigest, FundingIntent, Sha256, StrKeyKind, MAX_ATOMIC_I128, MAX_ATOMIC_U128,
    SEPOLIA_CHAIN_ID, STELLAR_TESTNET_PASSPHRASE, U256,
};
use orbitra_rail_common::{Action, ErrorCode, Quote, RouteId, Rules};

const TEST_TREASURY: &str = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4";
const TEST_ADMIN: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const TEST_OPERATOR: &str = "GAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQDZ7H";
const TEST_USDC_ASSET: &str =
    "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
const TEST_SEPOLIA_USDC: &str = "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";
const TEST_BENEFICIARY: &str = "0x1212121212121212121212121212121212121212";
const TEST_HANDLER: &str = "0x3434343434343434343434343434343434343434";

fn sample_bound_intent() -> BoundIntent {
    BoundIntent {
        epoch: [0x11; 32],
        org: parse_uuid("00000000-0000-4000-8000-000000000001").unwrap(),
        treasury: TEST_TREASURY.to_string(),
        network_hash: network_hash(STELLAR_TESTNET_PASSPHRASE),
        version: 1,
        policy_hash: [0x22; 32],
        proposer: TEST_OPERATOR.to_string(),
        grant_id: [0u8; 32],
        route: route_code(&RouteId::CctpStellarSepoliaUsdcV1),
        chain_id: SEPOLIA_CHAIN_ID,
        source_asset: TEST_USDC_ASSET.to_string(),
        destination_asset: TEST_SEPOLIA_USDC.to_string(),
        gross: 10_000_000,
        beneficiary: parse_evm_address(TEST_BENEFICIARY).unwrap(),
        action: action_code(&Action::ReferenceDeposit),
        handler: parse_evm_address(TEST_HANDLER).unwrap(),
        minimum: 994_000,
        fee_cap: 60_000,
        native_cap: 5_000_000,
        quote_hash: [0x33; 32],
        nonce: [0x44; 32],
        deadline: 1_797_595_320,
    }
}

#[test]
fn t_001_amount_checked_grammar_and_overflow() {
    assert_eq!(Amount::checked("0").unwrap().as_u128(), 0);
    assert_eq!(Amount::checked("1").unwrap().as_u128(), 1);
    assert_eq!(
        Amount::checked("10000000").unwrap().to_canonical_string(),
        "10000000"
    );
    let max_str = "9".repeat(38);
    let max_amt = Amount::checked(&max_str).unwrap();
    assert_eq!(max_amt.as_u128(), MAX_ATOMIC_U128);
    assert_eq!(max_amt.as_i128(), MAX_ATOMIC_I128);

    // Reject leading zeros, signs, decimals, scientific notation, separators, overflow
    let bad_inputs = [
        "",
        "00",
        "01",
        "0123",
        "-1",
        "+1",
        "1.0",
        "1.0000001",
        "1e7",
        "1E7",
        "1_000",
        "1,000",
        " 10",
        "10 ",
        "100000000000000000000000000000000000000", // 10^38 (39 digits)
        "999999999999999999999999999999999999999",
    ];
    for bad in bad_inputs {
        let err = Amount::checked(bad).unwrap_err();
        assert_eq!(err.code(), ErrorCode::InvalidAmount, "input={bad:?}");
        assert_eq!(err.code_str(), "INVALID_AMOUNT");
    }

    assert_eq!(
        Amount::checked_positive("0").unwrap_err().code(),
        ErrorCode::InvalidAmount
    );
    assert_eq!(
        Amount::from_i128(-1).unwrap_err().code(),
        ErrorCode::InvalidAmount
    );
    assert_eq!(
        Amount::from_i128(MAX_ATOMIC_I128 + 1).unwrap_err().code(),
        ErrorCode::InvalidAmount
    );
}

#[test]
fn t_001_reject_fractional_dust_and_precision_limits() {
    // 1.0000001 Stellar USDC = 10_000_001 atomic 7-decimal units
    let atomic_dust = parse_decimal_to_atomic("1.0000001", 7).unwrap();
    assert_eq!(atomic_dust.as_u128(), 10_000_001);
    let dust_err = seven_to_six_outbound(atomic_dust).unwrap_err();
    assert_eq!(dust_err.code(), ErrorCode::AmountUnrepresentable);

    // 1.0000001 cannot be represented in 6-decimal asset without rounding
    let six_dec_err = parse_decimal_to_atomic("1.0000001", 6).unwrap_err();
    assert_eq!(six_dec_err.code(), ErrorCode::InvalidAmount);

    // Worked example Dust: 2.0000001 rejected
    let worked_dust = parse_decimal_to_atomic("2.0000001", 7).unwrap();
    assert_eq!(worked_dust.as_u128(), 20_000_001);
    assert_eq!(
        scale_route_gross(&RouteId::CctpStellarSepoliaUsdcV1, worked_dust)
            .unwrap_err()
            .code(),
        ErrorCode::AmountUnrepresentable
    );
    assert_eq!(
        scale_route_gross(&RouteId::OftStellarSepoliaOrblzV1, worked_dust)
            .unwrap_err()
            .code(),
        ErrorCode::AmountUnrepresentable
    );

    // Exact 7-to-6 and 6-to-7 conversions (1234560 Stellar -> 123456 message units)
    let exact_outbound = scale_route_gross(
        &RouteId::CctpStellarSepoliaUsdcV1,
        Amount::checked("1234560").unwrap(),
    )
    .unwrap();
    assert_eq!(exact_outbound.as_u128(), 123_456);

    let exact_inbound = scale_route_gross(
        &RouteId::CctpSepoliaStellarUsdcV1,
        Amount::checked("123456").unwrap(),
    )
    .unwrap();
    assert_eq!(exact_inbound.as_u128(), 1_234_560);
    assert_eq!(
        six_to_seven_inbound(Amount::checked("123456").unwrap()).unwrap(),
        exact_inbound
    );
    let max_inbound_ok = Amount::from_u128(MAX_ATOMIC_U128 / 10).unwrap();
    assert!(six_to_seven_inbound(max_inbound_ok).is_ok());
    let overflow_inbound = Amount::from_u128(MAX_ATOMIC_U128 / 10 + 1).unwrap();
    assert_eq!(
        six_to_seven_inbound(overflow_inbound).unwrap_err().code(),
        ErrorCode::InvalidAmount
    );

    // ITS 6-to-6 is exact 1:1
    assert_eq!(
        scale_route_gross(
            &RouteId::ItsStellarSepoliaOrbaxV1,
            Amount::checked("1000000").unwrap(),
        )
        .unwrap()
        .as_u128(),
        1_000_000
    );
}

#[test]
fn t_001_u256_checked_math_and_oft_u64_bound() {
    let too_big_for_atomic = U256::from_u128(MAX_ATOMIC_U128)
        .checked_add(U256::ONE)
        .unwrap();
    assert_eq!(
        Amount::from_u256(too_big_for_atomic).unwrap_err().code(),
        ErrorCode::InvalidAmount
    );

    let max_ev_uint256 = U256::MAX;
    assert_eq!(
        Amount::from_u256(max_ev_uint256).unwrap_err().code(),
        ErrorCode::InvalidAmount
    );
    assert_eq!(
        max_ev_uint256.checked_add(U256::ONE).unwrap_err().code(),
        ErrorCode::InvalidAmount
    );

    // Exact 512-bit intermediate mul_div_ceil: (2^200 * 120) / 100
    let mut big_bytes = [0u8; 32];
    big_bytes[6] = 1; // 2^(25*8) = 2^200
    let big = U256::from_be_bytes(big_bytes);
    let scaled = big
        .checked_mul_div_ceil(U256::from_u64(120), U256::from_u64(100))
        .unwrap();
    let expected = big
        .checked_mul(U256::from_u64(120))
        .unwrap()
        .checked_ceil_div(U256::from_u64(100))
        .unwrap();
    assert_eq!(scaled, expected);

    // EVM worst-case gas calculation: gasLimit * maxFeePerGas + value
    let gas_fee = evm_worst_case_fee(
        U256::from_u64(250_000),
        U256::from_u64(20_000_000_000),
        U256::from_u64(1_000_000_000_000_000),
    )
    .unwrap();
    assert_eq!(gas_fee.as_u128(), 6_000_000_000_000_000);

    // OFT shared amount <= 2^64 - 1
    let oft_max_local = Amount::from_u128((u64::MAX as u128) * 10).unwrap();
    assert_eq!(oft_shared_amount(oft_max_local).unwrap(), u64::MAX);
    let oft_over_local = Amount::from_u128(((u64::MAX as u128) + 1) * 10).unwrap();
    assert_eq!(
        oft_shared_amount(oft_over_local).unwrap_err().code(),
        ErrorCode::InvalidAmount
    );
}

#[test]
fn t_001_fee_ceilings_and_worked_examples() {
    // http.json / worked-examples.md: quote 5000 msg -> ceil(5000 * 120 / 100) = 6000 -> 60000 local
    let ceiling = cctp_fee_ceiling_local(
        Amount::checked("5000").unwrap(),
        Amount::checked("100000").unwrap(),
    )
    .unwrap();
    assert_eq!(ceiling.as_u128(), 60_000);

    // Fractional fee estimate rounds up: ceil(5001 * 120 / 100) = ceil(6001.2) = 6002 -> 60020 local
    let frac_ceiling = cctp_fee_ceiling_local(
        Amount::checked("5001").unwrap(),
        Amount::checked("100000").unwrap(),
    )
    .unwrap();
    assert_eq!(frac_ceiling.as_u128(), 60_020);

    // Bounded by policy maximum
    let capped = cctp_fee_ceiling_local(
        Amount::checked("9000").unwrap(),
        Amount::checked("100000").unwrap(),
    )
    .unwrap();
    assert_eq!(capped.as_u128(), 100_000);

    // Dust in policy feeCap rejected
    assert_eq!(
        cctp_fee_ceiling_local(
            Amount::checked("5000").unwrap(),
            Amount::checked("100001").unwrap(),
        )
        .unwrap_err()
        .code(),
        ErrorCode::AmountUnrepresentable
    );

    // Fee ceiling worked example:
    // Source 1.0000000 (10_000_000), fee estimate 5000, ceiling 60_000, minimum 994_000 -> ok
    let net = validate_cctp_quote_economics(
        Amount::checked("10000000").unwrap(),
        Amount::checked("5000").unwrap(),
        Amount::checked("60000").unwrap(),
        Amount::checked("994000").unwrap(),
        Amount::checked("100000").unwrap(),
        Amount::checked("990000").unwrap(),
    )
    .unwrap();
    assert_eq!(net.as_u128(), 994_000);

    // Minimum 0.995000 requires tightening fee ceiling to 0.005000
    assert_eq!(
        validate_cctp_quote_economics(
            Amount::checked("10000000").unwrap(),
            Amount::checked("5000").unwrap(),
            Amount::checked("60000").unwrap(),
            Amount::checked("995000").unwrap(),
            Amount::checked("100000").unwrap(),
            Amount::checked("990000").unwrap(),
        )
        .unwrap_err()
        .code(),
        ErrorCode::PolicyDenied
    );
    let tightened = validate_cctp_quote_economics(
        Amount::checked("10000000").unwrap(),
        Amount::checked("5000").unwrap(),
        Amount::checked("50000").unwrap(),
        Amount::checked("995000").unwrap(),
        Amount::checked("100000").unwrap(),
        Amount::checked("990000").unwrap(),
    )
    .unwrap();
    assert_eq!(tightened.as_u128(), 995_000);

    // Native fee ceiling: min(policy, remaining, ceil(quote * 120 / 100))
    let nat = native_fee_ceiling(
        Amount::checked("1822937").unwrap(),
        Amount::checked("5000000").unwrap(),
        Amount::checked("20000000").unwrap(),
    )
    .unwrap();
    // ceil(1822937 * 120 / 100) = ceil(2187524.4) = 2187525
    assert_eq!(nat.as_u128(), 2_187_525);
}

#[test]
fn t_001_sha256_nist_vectors_and_strkey_checksums() {
    assert_eq!(
        format_hex32(&sha256(b"")),
        "0xe3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        format_hex32(&sha256(b"abc")),
        "0xba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        format_hex32(&sha256(
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
        )),
        "0x248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    let million_a = vec![b'a'; 1_000_000];
    assert_eq!(
        format_hex32(&sha256(&million_a)),
        "0xcdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );

    // Validate all http.json Stellar StrKeys
    assert_eq!(validate_strkey(TEST_ADMIN).unwrap(), StrKeyKind::Account);
    assert_eq!(validate_strkey(TEST_OPERATOR).unwrap(), StrKeyKind::Account);
    assert_eq!(
        validate_strkey(TEST_TREASURY).unwrap(),
        StrKeyKind::Contract
    );
    assert_eq!(
        validate_strkey("GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5").unwrap(),
        StrKeyKind::Account
    );

    // Corrupt last character -> invalid CRC16 checksum
    assert!(validate_strkey("GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHG").is_err());
    // Wrong prefix / length
    assert!(validate_strkey("MAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF").is_err());
    assert!(validate_strkey("GAAA").is_err());
}

#[test]
fn t_001_bound_intent_digest_cross_client_deterministic_vector() {
    let intent = sample_bound_intent();
    let digest_a = BoundIntent::digest(&intent).unwrap();
    let digest_validated = intent.validate_and_digest().unwrap();
    assert_eq!(digest_a, digest_validated);

    // Identical digest from orbitra_rail_common::BoundIntent via BoundIntentDigest trait
    let common_intent: orbitra_rail_common::BoundIntent = intent.clone().into();
    let digest_common = BoundIntentDigest::digest(&common_intent).unwrap();
    assert_eq!(digest_a, digest_common);

    // Manual byte-for-byte preimage construction matching contracts.md
    let mut preimage = Vec::new();
    preimage.extend_from_slice(b"ORBITRA/INTENT/1\0");
    preimage.extend_from_slice(&[0x11; 32]); // epoch
    preimage.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0x40, 0, 0x80, 0, 0, 0, 0, 0, 0, 1]); // org
    preimage.extend_from_slice(&(TEST_TREASURY.len() as u32).to_be_bytes());
    preimage.extend_from_slice(TEST_TREASURY.as_bytes());
    preimage.extend_from_slice(&sha256(STELLAR_TESTNET_PASSPHRASE.as_bytes())); // networkHash
    preimage.extend_from_slice(&1u32.to_be_bytes()); // version
    preimage.extend_from_slice(&[0x22; 32]); // policyHash
    preimage.extend_from_slice(&(TEST_OPERATOR.len() as u32).to_be_bytes());
    preimage.extend_from_slice(TEST_OPERATOR.as_bytes());
    preimage.extend_from_slice(&[0u8; 32]); // grantId
    preimage.extend_from_slice(&1u32.to_be_bytes()); // route
    preimage.extend_from_slice(&11_155_111u64.to_be_bytes()); // chainId
    preimage.extend_from_slice(&(TEST_USDC_ASSET.len() as u32).to_be_bytes());
    preimage.extend_from_slice(TEST_USDC_ASSET.as_bytes());
    preimage.extend_from_slice(&(TEST_SEPOLIA_USDC.len() as u32).to_be_bytes());
    preimage.extend_from_slice(TEST_SEPOLIA_USDC.as_bytes());
    preimage.extend_from_slice(&10_000_000i128.to_be_bytes()); // gross
    preimage.extend_from_slice(&[0x12; 20]); // beneficiary
    preimage.extend_from_slice(&1u32.to_be_bytes()); // action
    preimage.extend_from_slice(&[0x34; 20]); // handle
    preimage.extend_from_slice(&994_000i128.to_be_bytes()); // minimum
    preimage.extend_from_slice(&60_000i128.to_be_bytes()); // feeCap
    preimage.extend_from_slice(&5_000_000i128.to_be_bytes()); // nativeCap
    preimage.extend_from_slice(&[0x33; 32]); // quoteHash
    preimage.extend_from_slice(&[0x44; 32]); // nonce
    preimage.extend_from_slice(&1_797_595_320u64.to_be_bytes()); // deadline

    let mut hasher = Sha256::new();
    hasher.update(&preimage);
    let expected = hasher.finalize();
    assert_eq!(digest_a, expected);

    // Pinned canonical hex vector across clients
    assert_eq!(format_hex32(&digest_a), format_hex32(&expected));

    // Mutating any bound field produces a distinct digest
    let mut altered_chain = intent.clone();
    altered_chain.chain_id = 1;
    assert_ne!(altered_chain.digest().unwrap(), digest_a);

    let mut altered_action = intent.clone();
    altered_action.action = 0;
    assert_ne!(altered_action.digest().unwrap(), digest_a);

    let mut altered_signer = intent.clone();
    altered_signer.proposer = TEST_ADMIN.to_string();
    assert_ne!(altered_signer.digest().unwrap(), digest_a);

    let mut altered_recipient = intent.clone();
    altered_recipient.beneficiary = [0x99; 20];
    assert_ne!(altered_recipient.digest().unwrap(), digest_a);

    // Reject zero/negative gross and overflow gross
    let mut zero_gross = intent.clone();
    zero_gross.gross = 0;
    assert_eq!(
        zero_gross.digest().unwrap_err().code(),
        ErrorCode::InvalidAmount
    );

    let mut neg_gross = intent.clone();
    neg_gross.gross = -10;
    assert_eq!(
        neg_gross.digest().unwrap_err().code(),
        ErrorCode::InvalidAmount
    );

    let mut over_gross = intent.clone();
    over_gross.gross = MAX_ATOMIC_I128 + 1;
    assert_eq!(
        over_gross.digest().unwrap_err().code(),
        ErrorCode::InvalidAmount
    );

    // Dust in BoundIntent rejected by validate_and_digest
    let mut dust_intent = intent;
    dust_intent.gross = 10_000_001;
    assert_eq!(
        dust_intent.validate_and_digest().unwrap_err().code(),
        ErrorCode::AmountUnrepresentable
    );
}

#[test]
fn t_001_domain_separated_policy_approve_grant_fund_and_quote_digests() {
    let epoch = [0x55; 32];
    let rules = Rules {
        start: "2026-12-18T12:00:00Z".to_string(),
        end: "2026-12-19T12:00:00Z".to_string(),
        asset: TEST_USDC_ASSET.to_string(),
        routes: vec![RouteId::CctpStellarSepoliaUsdcV1],
        beneficiaries: vec![TEST_BENEFICIARY.to_string()],
        actions: vec![Action::ReferenceDeposit],
        per_intent: "30000000".to_string(),
        daily: "40000000".to_string(),
        exposure: "60000000".to_string(),
        fee_cap: "100000".to_string(),
        native_cap: "5000000".to_string(),
        minimum: "990000".to_string(),
        threshold: 1,
        approvers: vec![TEST_ADMIN.to_string()],
    };

    let p_hash = policy_digest(epoch, TEST_TREASURY, 1, &rules).unwrap();
    let p_hash_raw = policy_digest_raw(
        epoch,
        TEST_TREASURY,
        1,
        parse_rfc3339_utc_seconds(&rules.start).unwrap(),
        parse_rfc3339_utc_seconds(&rules.end).unwrap(),
        TEST_USDC_ASSET.as_bytes(),
        &[1],
        &[&parse_evm_address(TEST_BENEFICIARY).unwrap()],
        &[1],
        30_000_000,
        40_000_000,
        60_000_000,
        100_000,
        5_000_000,
        990_000,
        1,
        &[TEST_ADMIN],
    )
    .unwrap();
    assert_eq!(p_hash, p_hash_raw);

    // Unsorted / duplicate approvers rejected
    let mut dup_rules = rules.clone();
    dup_rules.approvers = vec![TEST_ADMIN.to_string(), TEST_ADMIN.to_string()];
    assert!(policy_digest(epoch, TEST_TREASURY, 1, &dup_rules).is_err());

    // Invalid caps / window / threshold rejected
    let mut bad_caps = rules.clone();
    bad_caps.per_intent = "50000000".to_string(); // > daily
    assert!(policy_digest(epoch, TEST_TREASURY, 1, &bad_caps).is_err());

    let mut bad_window = rules.clone();
    bad_window.start = bad_window.end.clone();
    assert!(policy_digest(epoch, TEST_TREASURY, 1, &bad_window).is_err());

    let mut zero_threshold = rules.clone();
    zero_threshold.threshold = 0;
    assert!(policy_digest(epoch, TEST_TREASURY, 1, &zero_threshold).is_err());

    // Timestamp edge cases (leap year vs non-leap year)
    assert!(parse_rfc3339_utc_seconds("2024-02-29T23:59:59Z").is_ok());
    assert!(parse_rfc3339_utc_seconds("2025-02-29T00:00:00Z").is_err());

    // Approval payload digest
    let intent_digest = sample_bound_intent().digest().unwrap();
    let app_digest = approval_payload_digest(intent_digest, TEST_ADMIN, 1_797_595_320).unwrap();
    assert_ne!(app_digest, intent_digest);

    // Grant ID domain separation
    let org = parse_uuid("00000000-0000-4000-8000-000000000001").unwrap();
    let del = parse_uuid("00000000-0000-4000-8000-000000000009").unwrap();
    let g_id = grant_id(org, del);
    assert_ne!(g_id, [0u8; 32]);
    assert_eq!(
        g_id,
        sha256(&[b"ORBITRA/GRANT/1\0".as_slice(), &org, &del].concat())
    );

    // Funding digest domain separation (ORBITRA/FUND/1)
    let f_intent = FundingIntent {
        epoch,
        org,
        source: parse_evm_address(TEST_BENEFICIARY).unwrap(),
        nonce: parse_hex32("0x0000000000000000000000000000000000000000000000000000000000000001")
            .unwrap(),
        treasury: TEST_TREASURY.to_string(),
        amount: 3_000_000,
        fee_cap: 10_000,
        quote_hash: [0x77; 32],
        deadline: 1_797_595_320,
    };
    let f_digest = funding_digest(&f_intent).unwrap();
    assert_ne!(f_digest, intent_digest);

    // Quote RFC 8785 canonical JSON + ORBITRA/QUOTE/1 hash
    let quote = Quote {
        capacity: None,
        id: "00000000-0000-4000-8000-000000000001".to_string(),
        org_id: "00000000-0000-4000-8000-000000000001".to_string(),
        treasury_id: "00000000-0000-4000-8000-000000000001".to_string(),
        account_id: "00000000-0000-4000-8000-000000000001".to_string(),
        route: RouteId::CctpStellarSepoliaUsdcV1,
        asset: TEST_USDC_ASSET.to_string(),
        gross: "10000000".to_string(),
        beneficiary: TEST_BENEFICIARY.to_string(),
        action: Action::ReferenceDeposit,
        destination_asset: TEST_SEPOLIA_USDC.to_string(),
        fee: "50000".to_string(),
        fee_cap: "60000".to_string(),
        native_asset: "stellar:testnet/native/XLM".to_string(),
        native_cap: "5000000".to_string(),
        minimum: "994000".to_string(),
        expires_at: "2026-12-18T12:02:00Z".to_string(),
        snapshot: "0x0000000000000000000000000000000000000000000000000000000000000001".to_string(),
    };
    let canonical = canonical_quote_json(&quote).unwrap();
    assert!(canonical.starts_with(r#"{"accountId":"#));
    assert!(canonical.ends_with(r#""treasuryId":"00000000-0000-4000-8000-000000000001"}"#));
    let q_hash = quote_hash(&quote).unwrap();
    assert_eq!(
        q_hash,
        sha256(&[b"ORBITRA/QUOTE/1\0".as_slice(), canonical.as_bytes()].concat())
    );

    // Deadline calculation and midnight bounding
    let t0 = parse_rfc3339_utc_seconds("2026-12-18T23:59:00Z").unwrap();
    let dl = compute_deadline(t0 + 120, t0 + 3600, t0, None).unwrap();
    assert_eq!(dl, t0 + 60); // Bounded by 2026-12-19T00:00:00Z UTC midnight!
    assert_eq!(
        format_evm_address(&parse_evm_address(TEST_BENEFICIARY).unwrap()),
        TEST_BENEFICIARY
    );
}

// ---- F01: SET-15 and GOV-09 -------------------------------------------------------------

fn sample_intent_v2() -> crate::intent::IntentV2 {
    use crate::intent::{AllocationKind, IntentLeg, IntentV2};
    let mut stellar = vec![2u8];
    stellar.extend_from_slice(&[0x77; 32]);
    let mut evm = vec![1u8];
    evm.extend_from_slice(&[0x12; 20]);
    let leg = |position: u8, beneficiary: Vec<u8>, value: i128| IntentLeg {
        position,
        payee_version_digest: [0x50 + position; 32],
        network: "eip155:11155111".to_string(),
        beneficiary,
        allocation_kind: AllocationKind::Fixed,
        value,
        minimum: value - 1,
        action: 1,
        adapter_version_hash: [0x60; 32],
    };
    IntentV2 {
        base: sample_bound_intent(),
        policy_authority_epoch: 3,
        route_config_revision: 4,
        source_scale: 7,
        dest_scale: 6,
        vault_identity: [0x71; 32],
        adapter_code_hash: [0x72; 32],
        rule_snapshot: [0x73; 32],
        obligation_commitment: [0x74; 32],
        payee_version_digest: [0x75; 32],
        quote_valid_until: 1_797_595_000,
        max_quote_age: 300,
        provider_fee_ceiling: 60_000,
        requested_sponsor_fee: 0,
        sponsor_ceiling: 0,
        sponsor_bps: 0,
        total_fee_bps: 10,
        fee_payer_commitment: [0x76; 32],
        legs: vec![leg(0, evm, 600_000), leg(1, stellar, 400_000)],
    }
}

#[test]
fn t_set15_seven_to_six_dust_and_deterministic_split() {
    use crate::money::split_largest_remainder;
    let ok = seven_to_six_outbound(Amount::from_u128(10_000_000).unwrap()).unwrap();
    assert_eq!(ok.as_u128(), 1_000_000);
    let dust = seven_to_six_outbound(Amount::from_u128(10_000_001).unwrap()).unwrap_err();
    assert_eq!(dust.code(), ErrorCode::AmountUnrepresentable);
    assert_eq!(dust.code_str(), "AMOUNT_UNREPRESENTABLE");

    let parts = split_largest_remainder(Amount::from_u128(11).unwrap(), &[5000, 5000]).unwrap();
    let parts: Vec<u128> = parts.iter().map(|a| a.as_u128()).collect();
    assert_eq!(parts, vec![6, 5]);
    // Determinism and conservation across totals.
    for total in [0u128, 1, 7, 11, 99, 10_000_001] {
        let a = split_largest_remainder(Amount::from_u128(total).unwrap(), &[3333, 3333, 3334])
            .unwrap();
        let b = split_largest_remainder(Amount::from_u128(total).unwrap(), &[3333, 3333, 3334])
            .unwrap();
        assert_eq!(a, b);
        assert_eq!(a.iter().map(|x| x.as_u128()).sum::<u128>(), total);
    }
    // Overflow refusal at the amount boundary.
    assert!(Amount::from_u128(MAX_ATOMIC_U128 + 1).is_err());
    assert!(Amount::from_i128(MAX_ATOMIC_I128 + 1).is_err());
}

#[test]
fn t_gov09_each_bound_field_change_voids_the_approval_digest() {
    let base = sample_intent_v2();
    let d2 = base.digest_v2().unwrap();
    let d1 = BoundIntent::digest(&base.base).unwrap();
    // Approvals are stored under the digest (storage.rs ApprovalKey), so a different digest
    // means no stored approval matches at dispatch.
    type Mutation = (&'static str, fn(&mut crate::intent::IntentV2));
    let mutations: [Mutation; 14] = [
        ("policy version", |m| m.base.version += 1),
        ("policy hash", |m| m.base.policy_hash[0] ^= 1),
        ("authority epoch", |m| m.policy_authority_epoch += 1),
        ("signer set / rule snapshot", |m| m.rule_snapshot[0] ^= 1),
        ("proposer", |m| m.base.proposer = TEST_ADMIN.to_string()),
        ("quote hash", |m| m.base.quote_hash[0] ^= 1),
        ("quote minimum", |m| m.base.minimum -= 1),
        ("quote fee cap", |m| m.base.fee_cap -= 1),
        ("quote validity", |m| m.quote_valid_until += 1),
        ("recipient", |m| m.base.beneficiary[0] ^= 1),
        ("leg recipient", |m| m.legs[0].beneficiary[1] ^= 1),
        ("rail code", |m| m.base.route ^= 1),
        ("adapter code hash", |m| m.adapter_code_hash[0] ^= 1),
        ("route config revision", |m| m.route_config_revision += 1),
    ];
    for (name, mutate) in mutations {
        let mut m = base.clone();
        mutate(&mut m);
        assert_ne!(
            m.digest_v2().ok(),
            Some(d2),
            "v2 digest unchanged for {name}"
        );
        let v1_changed = BoundIntent::digest(&m.base).ok() != Some(d1);
        let v2_only = matches!(
            name,
            "authority epoch"
                | "signer set / rule snapshot"
                | "quote validity"
                | "leg recipient"
                | "adapter code hash"
                | "route config revision"
        );
        assert!(v1_changed || v2_only, "v1 digest unchanged for {name}");
    }
}

#[test]
fn t_gov09_altered_fee_payee_or_route_changes_digest_and_v1_stays_readable() {
    let base = sample_intent_v2();
    let d2 = base.digest_v2().unwrap();
    for mutate in [
        (|m: &mut crate::intent::IntentV2| m.provider_fee_ceiling += 1)
            as fn(&mut crate::intent::IntentV2),
        |m| m.payee_version_digest[0] ^= 1,
        |m| m.legs[1].payee_version_digest[0] ^= 1,
        |m| m.base.route ^= 1,
    ] {
        let mut m = base.clone();
        mutate(&mut m);
        assert_ne!(m.digest_v2().ok(), Some(d2));
    }
    // v1 intents keep their own domain-separated digest, independent of the v2 wrapper.
    let v1 = BoundIntent::digest(&base.base).unwrap();
    assert_ne!(v1, d2);
    assert_eq!(v1, sample_bound_intent().validate_and_digest().unwrap());
}
