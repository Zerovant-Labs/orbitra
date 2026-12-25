pub mod command;
pub mod observe;
pub mod registration;
pub mod rpc;

use command::{
    compute_native_cap_ceiling, decode_stellar_strkey, frozen_sepolia_its, frozen_stellar_its,
    hex_encode_prefixed, parse_canonical_amount, parse_evm_address, parse_rfc3339_utc_seconds,
    sha256, stellar_testnet_network_hash, validate_its_fee_and_quote_window,
    validate_trusted_chains, AxelarError, ItsCommand, ItsCommandExpectation, ItsFeeQuoteCheck,
    StellarAddressKind, ACTION_TRANSFER, AXELAR_SEPOLIA_CHAIN, AXELAR_STELLAR_CHAIN,
    ORBAX_DECIMALS, ORBAX_MAX_ATOMIC, ORBAX_MIN_ATOMIC, ORBAX_RUNTIME_ASSET_ID,
    QUOTE_VALID_SECONDS, ROUTE_CODE_ITS_OUT, SEPOLIA_CHAIN_ID, STELLAR_NATIVE_ASSET_ID,
};
use orbitra_rail_common::{
    Action, BoundIntent, ChainTransaction, DomainError, EvidenceLevel, NetworkId, Prepared, Quote,
    QuoteRequest, RailFact, RailV1, RouteCapability, RouteId, B32,
};

pub const ITS_CAPABILITY_CHECKED_AT: &str = "2026-12-15T00:00:00Z";
pub const ITS_DISABLED_REASON: &str =
    "Awaiting testnet evidence (B03); route disabled in LOCAL mode";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItsQuoteFixtureParams {
    pub quote_id: String,
    pub org_id: String,
    pub destination_asset: String,
    pub quoted_xlm_stroops: i128,
    pub policy_native_cap: Option<i128>,
    pub policy_fee_cap: Option<i128>,
    pub policy_minimum: Option<i128>,
    pub quoted_at: String,
    pub expires_at: String,
    pub now: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItsPrepareFixtureParams {
    pub token_id: B32,
    pub command_id: B32,
    pub message_id: String,
    pub expected_epoch: B32,
    pub expected_source_asset: String,
    pub expected_destination_asset: String,
    pub quoted_xlm_stroops: i128,
    pub policy_native_cap: Option<i128>,
    pub now_unix: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparedItsFixture {
    pub digest: B32,
    pub command: ItsCommand,
    pub encoded_command: Vec<u8>,
    pub hub_payload: Vec<u8>,
}

pub struct ItsRail;

impl ItsRail {
    pub fn capabilities_fixture() -> Vec<RouteCapability> {
        vec![RouteCapability {
            route: RouteId::ItsStellarSepoliaOrbaxV1,
            source: NetworkId::StellarTestnet,
            destination: NetworkId::Eip15511155111,
            asset: ORBAX_RUNTIME_ASSET_ID.to_string(),
            destination_asset: ORBAX_RUNTIME_ASSET_ID.to_string(),
            actions: vec![Action::Transfer],
            evidence: EvidenceLevel::Unverified,
            available: false,
            reason: ITS_DISABLED_REASON.to_string(),
            checked_at: ITS_CAPABILITY_CHECKED_AT.to_string(),
        }]
    }

    pub fn validate_quote_request(req: &QuoteRequest) -> Result<i128, AxelarError> {
        if req.route != RouteId::ItsStellarSepoliaOrbaxV1 {
            return Err(AxelarError::UnsupportedRoute(
                "ItsRail supports only its-stellar-sepolia-orbax-v1",
            ));
        }
        if req.action != Action::Transfer {
            return Err(AxelarError::UnsupportedRoute(
                "ItsRail supports only TRANSFER action",
            ));
        }
        if req.asset != ORBAX_RUNTIME_ASSET_ID {
            return Err(AxelarError::UnsupportedRoute(
                "ItsRail asset must match runtime:ORBAX:ITS",
            ));
        }
        let beneficiary = parse_evm_address(&req.beneficiary)?;
        if beneficiary == [0u8; 20] {
            return Err(AxelarError::InvalidAddress(
                "beneficiary EVM address must not be zero",
            ));
        }
        let gross = parse_canonical_amount(&req.gross)?;
        if !(ORBAX_MIN_ATOMIC..=ORBAX_MAX_ATOMIC).contains(&gross) {
            return Err(AxelarError::AmountOutOfRange {
                amount: gross,
                min: ORBAX_MIN_ATOMIC,
                max: ORBAX_MAX_ATOMIC,
            });
        }
        Ok(gross)
    }

    pub fn quote_fixture(
        req: &QuoteRequest,
        params: &ItsQuoteFixtureParams,
    ) -> Result<Quote, AxelarError> {
        let gross = Self::validate_quote_request(req)?;
        if params.destination_asset != ORBAX_RUNTIME_ASSET_ID {
            return Err(AxelarError::UnsupportedRoute(
                "ItsRail destination asset must match runtime:ORBAX:ITS",
            ));
        }
        let native_cap =
            compute_native_cap_ceiling(params.quoted_xlm_stroops, params.policy_native_cap)?;
        let fee_cap = params.policy_fee_cap.unwrap_or(0);
        let minimum = params.policy_minimum.unwrap_or(gross - fee_cap);

        validate_its_fee_and_quote_window(&ItsFeeQuoteCheck {
            gross,
            token_fee: 0,
            token_fee_cap: fee_cap,
            minimum,
            quoted_xlm_stroops: params.quoted_xlm_stroops,
            native_cap,
            policy_native_cap: params.policy_native_cap,
            quoted_at_rfc3339: &params.quoted_at,
            expires_at_rfc3339: &params.expires_at,
            now_rfc3339: &params.now,
        })?;

        let mut quote = Quote {
            capacity: None,
            id: params.quote_id.clone(),
            org_id: params.org_id.clone(),
            treasury_id: req.treasury_id.clone(),
            account_id: req.account_id.clone(),
            route: req.route.clone(),
            asset: req.asset.clone(),
            gross: req.gross.clone(),
            beneficiary: req.beneficiary.clone(),
            action: req.action.clone(),
            destination_asset: params.destination_asset.clone(),
            fee: "0".to_string(),
            fee_cap: fee_cap.to_string(),
            native_asset: STELLAR_NATIVE_ASSET_ID.to_string(),
            native_cap: native_cap.to_string(),
            minimum: minimum.to_string(),
            expires_at: params.expires_at.clone(),
            snapshot: String::new(),
        };
        quote.snapshot = compute_quote_snapshot_hash(&quote);
        Ok(quote)
    }

    pub fn validate_bound_intent(
        intent: &BoundIntent,
        expected_epoch: &B32,
        expected_source_asset: &str,
        expected_destination_asset: &str,
        now_unix: u64,
    ) -> Result<B32, AxelarError> {
        if *expected_epoch == [0u8; 32] || intent.epoch != *expected_epoch {
            return Err(AxelarError::InvalidProof("intent epoch mismatch"));
        }
        if intent.network_hash != stellar_testnet_network_hash() {
            return Err(AxelarError::UnsupportedChain(
                "intent network_hash does not match Stellar Testnet passphrase",
            ));
        }
        if intent.route != ROUTE_CODE_ITS_OUT {
            return Err(AxelarError::UnsupportedRoute(
                "intent route code must equal 4 (its-stellar-sepolia-orbax-v1)",
            ));
        }
        if intent.chain_id != SEPOLIA_CHAIN_ID {
            return Err(AxelarError::UnsupportedChain(
                "intent chain_id must equal 11155111 (ethereum-sepolia)",
            ));
        }
        if intent.source_asset != expected_source_asset
            || intent.destination_asset != expected_destination_asset
        {
            return Err(AxelarError::UnsupportedRoute(
                "intent source or destination asset mismatch",
            ));
        }
        if intent.action != ACTION_TRANSFER {
            return Err(AxelarError::UnsupportedRoute(
                "ITS only supports TRANSFER (action=0) in H",
            ));
        }
        if intent.handler != [0u8; 20] {
            return Err(AxelarError::ArbitraryDataForbidden);
        }
        if intent.beneficiary == [0u8; 20] {
            return Err(AxelarError::InvalidAddress(
                "intent beneficiary must be non-zero",
            ));
        }
        if intent.nonce == [0u8; 32] {
            return Err(AxelarError::InvalidProof("intent nonce must be non-zero"));
        }
        if now_unix >= intent.deadline {
            return Err(AxelarError::StaleQuote("intent deadline expired"));
        }
        if !(ORBAX_MIN_ATOMIC..=ORBAX_MAX_ATOMIC).contains(&intent.gross) {
            return Err(AxelarError::AmountOutOfRange {
                amount: intent.gross,
                min: ORBAX_MIN_ATOMIC,
                max: ORBAX_MAX_ATOMIC,
            });
        }
        if intent.fee_cap < 0 || intent.fee_cap >= intent.gross {
            return Err(AxelarError::FeeExceedsGross {
                fee: intent.fee_cap,
                gross: intent.gross,
            });
        }
        if intent.minimum <= 0 || (intent.gross - intent.fee_cap) < intent.minimum {
            return Err(AxelarError::NetBelowMinimum {
                net: intent.gross - intent.fee_cap,
                minimum: intent.minimum,
            });
        }
        if intent.native_cap <= 0 {
            return Err(AxelarError::NonPositiveAmount);
        }
        let _ = decode_stellar_strkey(&intent.treasury, Some(StellarAddressKind::Contract))?;
        let _ = decode_stellar_strkey(&intent.proposer, None)?;
        compute_intent_digest(intent)
    }

    pub fn prepare_fixture(
        intent: &BoundIntent,
        params: &ItsPrepareFixtureParams,
    ) -> Result<PreparedItsFixture, AxelarError> {
        validate_trusted_chains(AXELAR_STELLAR_CHAIN, AXELAR_SEPOLIA_CHAIN)?;
        let _ = frozen_stellar_its()?;
        let _ = frozen_sepolia_its()?;

        let digest = Self::validate_bound_intent(
            intent,
            &params.expected_epoch,
            &params.expected_source_asset,
            &params.expected_destination_asset,
            params.now_unix,
        )?;
        let ceiling =
            compute_native_cap_ceiling(params.quoted_xlm_stroops, params.policy_native_cap)?;
        if intent.native_cap < params.quoted_xlm_stroops {
            return Err(AxelarError::NativeCapTooLow {
                cap: intent.native_cap,
                required: params.quoted_xlm_stroops,
            });
        }
        if intent.native_cap > ceiling {
            return Err(AxelarError::NativeCapExceedsCeiling {
                cap: intent.native_cap,
                ceiling,
            });
        }

        let sender = decode_stellar_strkey(&intent.treasury, Some(StellarAddressKind::Contract))?;
        let command = ItsCommand::new_canonical(
            params.command_id,
            params.message_id.clone(),
            params.token_id,
            sender,
            intent.beneficiary,
            intent.gross,
            intent.native_cap,
        )?;
        let encoded_command = command.encode()?;
        let parsed = command::parse_command(
            &encoded_command,
            &ItsCommandExpectation {
                token_id: params.token_id,
                sender: Some(sender),
                recipient: Some(intent.beneficiary),
                amount: Some(intent.gross),
                native_cap: Some(intent.native_cap),
            },
        )?;
        let hub_payload = command::encode_its_hub_transfer_payload(
            &parsed.token_id,
            &parsed.sender,
            &parsed.recipient,
            parsed.amount,
            &parsed.data,
        )?;
        let _ = ORBAX_DECIMALS;
        let _ = QUOTE_VALID_SECONDS;

        Ok(PreparedItsFixture {
            digest,
            command: parsed,
            encoded_command,
            hub_payload,
        })
    }

    pub fn validate_quote_expiry_seconds(
        quoted_at: &str,
        expires_at: &str,
    ) -> Result<u64, AxelarError> {
        let q = parse_rfc3339_utc_seconds(quoted_at)?;
        let e = parse_rfc3339_utc_seconds(expires_at)?;
        if e <= q {
            return Err(AxelarError::InvalidQuoteWindow(0));
        }
        let secs = e - q;
        if secs != QUOTE_VALID_SECONDS {
            return Err(AxelarError::InvalidQuoteWindow(secs));
        }
        Ok(secs)
    }
}

pub fn compute_intent_digest(intent: &BoundIntent) -> Result<B32, AxelarError> {
    if intent.treasury.len() != 56 || intent.proposer.len() != 56 {
        return Err(AxelarError::InvalidStrKey(
            "treasury and proposer must be 56-character StrKeys",
        ));
    }
    let mut preimage = Vec::with_capacity(512);
    preimage.extend_from_slice(b"ORBITRA/INTENT/1\0");
    preimage.extend_from_slice(&intent.epoch);
    preimage.extend_from_slice(&intent.org);
    push_len_bytes(&mut preimage, intent.treasury.as_bytes());
    preimage.extend_from_slice(&intent.network_hash);
    preimage.extend_from_slice(&intent.version.to_be_bytes());
    preimage.extend_from_slice(&intent.policy_hash);
    push_len_bytes(&mut preimage, intent.proposer.as_bytes());
    preimage.extend_from_slice(&intent.grant_id);
    preimage.extend_from_slice(&intent.route.to_be_bytes());
    preimage.extend_from_slice(&intent.chain_id.to_be_bytes());
    push_len_bytes(&mut preimage, intent.source_asset.as_bytes());
    push_len_bytes(&mut preimage, intent.destination_asset.as_bytes());
    preimage.extend_from_slice(&intent.gross.to_be_bytes());
    preimage.extend_from_slice(&intent.beneficiary);
    preimage.extend_from_slice(&intent.action.to_be_bytes());
    preimage.extend_from_slice(&intent.handler);
    preimage.extend_from_slice(&intent.minimum.to_be_bytes());
    preimage.extend_from_slice(&intent.fee_cap.to_be_bytes());
    preimage.extend_from_slice(&intent.native_cap.to_be_bytes());
    preimage.extend_from_slice(&intent.quote_hash);
    preimage.extend_from_slice(&intent.nonce);
    preimage.extend_from_slice(&intent.deadline.to_be_bytes());
    Ok(sha256(&preimage))
}

fn push_len_bytes(dst: &mut Vec<u8>, bytes: &[u8]) {
    dst.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    dst.extend_from_slice(bytes);
}

pub fn compute_quote_snapshot_hash(quote: &Quote) -> String {
    let route_str = match quote.route {
        RouteId::CctpStellarSepoliaUsdcV1 => "cctp-stellar-sepolia-usdc-v1",
        RouteId::CctpSepoliaStellarUsdcV1 => "cctp-sepolia-stellar-usdc-v1",
        RouteId::OftStellarSepoliaOrblzV1 => "oft-stellar-sepolia-orblz-v1",
        RouteId::ItsStellarSepoliaOrbaxV1 => "its-stellar-sepolia-orbax-v1",
    };
    let action_str = match quote.action {
        Action::Transfer => "TRANSFER",
        Action::ReferenceDeposit => "REFERENCE_DEPOSIT",
    };
    let pairs: [(&str, &str); 17] = [
        ("accountId", &quote.account_id),
        ("action", action_str),
        ("asset", &quote.asset),
        ("beneficiary", &quote.beneficiary),
        ("destinationAsset", &quote.destination_asset),
        ("expiresAt", &quote.expires_at),
        ("fee", &quote.fee),
        ("feeCap", &quote.fee_cap),
        ("gross", &quote.gross),
        ("id", &quote.id),
        ("minimum", &quote.minimum),
        ("nativeAsset", &quote.native_asset),
        ("nativeCap", &quote.native_cap),
        ("orgId", &quote.org_id),
        ("route", route_str),
        ("snapshot", &quote.snapshot),
        ("treasuryId", &quote.treasury_id),
    ];
    let mut json = String::from("{");
    for (idx, (k, v)) in pairs.iter().enumerate() {
        if idx > 0 {
            json.push(',');
        }
        push_json_str(&mut json, k);
        json.push(':');
        push_json_str(&mut json, v);
    }
    json.push('}');

    let mut preimage = Vec::with_capacity(16 + json.len());
    preimage.extend_from_slice(b"ORBITRA/QUOTE/1\0");
    preimage.extend_from_slice(json.as_bytes());
    hex_encode_prefixed(&sha256(&preimage))
}

fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use core::fmt::Write;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

impl RailV1 for ItsRail {
    async fn capabilities(&self) -> Result<Vec<RouteCapability>, DomainError> {
        Ok(Self::capabilities_fixture())
    }

    async fn quote(&self, req: QuoteRequest) -> Result<Quote, DomainError> {
        let _ = Self::validate_quote_request(&req);
        Err(DomainError::Unavailable)
    }

    async fn prepare(&self, _: BoundIntent) -> Result<Prepared, DomainError> {
        Err(DomainError::Unavailable)
    }

    async fn observe(&self, _: ChainTransaction) -> Result<Vec<RailFact>, DomainError> {
        Err(DomainError::Unavailable)
    }
}

#[cfg(test)]
#[path = "../../../tests/e05/E05-A.rs"]
mod e05_a_tests;

#[cfg(test)]
#[path = "../../../tests/e05/E05-P.rs"]
mod e05_p_tests;

#[cfg(test)]
#[path = "../../../tests/e05/E05-B.rs"]
mod e05_b_tests;
