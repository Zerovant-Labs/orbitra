pub mod observe;
pub mod packet;
pub mod rpc;

use orbitra_rail_common::{
    Action, BoundIntent, ChainTransaction, DomainError, EvidenceLevel, NetworkId, Prepared, Quote,
    QuoteRequest, RailFact, RailV1, RouteCapability, RouteId,
};
use packet::{
    compute_native_fee_cap, default_orbitra_lz_receive_options, evm_address_to_bytes32,
    hex_encode_prefixed, parse_canonical_amount, parse_evm_address, parse_hex32,
    parse_rfc3339_utc_seconds, parse_uuid, sha256, validate_and_build_packet,
    validate_orblz_request, validate_route_amount, LayerZeroError, OftMessagingFee, OftRouteConfig,
    OftSendParam, ORBLZ_DESTINATION_ASSET_ID, ORBLZ_SOURCE_ASSET_ID, OUTBOUND_MAX_ATOMIC_STELLAR,
    OUTBOUND_MIN_ATOMIC_STELLAR, ROUTE_OFT_OUTBOUND, SEPOLIA_CHAIN_ID, SEPOLIA_EID,
    STELLAR_NATIVE_ASSET_ID, STELLAR_TESTNET_EID, STELLAR_TESTNET_PASSPHRASE,
};

pub const OFT_CAPABILITY_CHECKED_AT: &str = "2026-12-16T00:00:00Z";
pub const OFT_DISABLED_REASON: &str =
    "Awaiting B02 verifier/executor readiness and live deployment wiring; disabled in LOCAL mode";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OftQuoteFixtureParams {
    pub quote_id: String,
    pub org_id: String,
    pub quoted_native_fee: i128,
    pub policy_native_cap: i128,
    pub policy_minimum: Option<i128>,
    pub expires_at: String,
}

pub struct OftRail;

impl OftRail {
    pub fn capabilities_fixture() -> Vec<RouteCapability> {
        vec![RouteCapability {
            route: RouteId::OftStellarSepoliaOrblzV1,
            source: NetworkId::StellarTestnet,
            destination: NetworkId::Eip15511155111,
            asset: ORBLZ_SOURCE_ASSET_ID.to_string(),
            destination_asset: ORBLZ_DESTINATION_ASSET_ID.to_string(),
            actions: vec![Action::Transfer],
            evidence: EvidenceLevel::Unverified,
            available: false,
            reason: OFT_DISABLED_REASON.to_string(),
            checked_at: OFT_CAPABILITY_CHECKED_AT.to_string(),
        }]
    }

    pub fn evaluate_route_capability(cfg: &OftRouteConfig) -> RouteCapability {
        match cfg.validate() {
            Ok(_) => RouteCapability {
                route: RouteId::OftStellarSepoliaOrblzV1,
                source: NetworkId::StellarTestnet,
                destination: NetworkId::Eip15511155111,
                asset: ORBLZ_SOURCE_ASSET_ID.to_string(),
                destination_asset: ORBLZ_DESTINATION_ASSET_ID.to_string(),
                actions: vec![Action::Transfer],
                evidence: EvidenceLevel::Unverified,
                available: false,
                reason: OFT_DISABLED_REASON.to_string(),
                checked_at: OFT_CAPABILITY_CHECKED_AT.to_string(),
            },
            Err(err) => RouteCapability {
                route: RouteId::OftStellarSepoliaOrblzV1,
                source: NetworkId::StellarTestnet,
                destination: NetworkId::Eip15511155111,
                asset: ORBLZ_SOURCE_ASSET_ID.to_string(),
                destination_asset: ORBLZ_DESTINATION_ASSET_ID.to_string(),
                actions: vec![Action::Transfer],
                evidence: EvidenceLevel::Unsupported,
                available: false,
                reason: format!("Route disabled: {err}"),
                checked_at: OFT_CAPABILITY_CHECKED_AT.to_string(),
            },
        }
    }

    pub fn validate_quote_request(req: &QuoteRequest) -> Result<i128, LayerZeroError> {
        if req.route != RouteId::OftStellarSepoliaOrblzV1 {
            return Err(LayerZeroError::UnsupportedRoute);
        }
        if req.asset != ORBLZ_SOURCE_ASSET_ID {
            return Err(LayerZeroError::UnsupportedAsset);
        }
        if req.action != Action::Transfer {
            return Err(LayerZeroError::UnsupportedAction);
        }
        validate_orblz_request(STELLAR_TESTNET_EID, SEPOLIA_EID, &req.asset, "TRANSFER")?;
        let _ = parse_uuid(&req.treasury_id)?;
        let _ = parse_uuid(&req.account_id)?;
        let beneficiary = parse_evm_address(&req.beneficiary)?;
        if beneficiary == [0u8; 20] {
            return Err(LayerZeroError::InvalidAddress(
                "beneficiary must not be zero",
            ));
        }
        let gross = parse_canonical_amount(&req.gross)?;
        let _ = validate_route_amount(gross)?;
        Ok(gross)
    }

    pub fn build_quote_fixture(
        req: &QuoteRequest,
        params: &OftQuoteFixtureParams,
    ) -> Result<Quote, LayerZeroError> {
        let _ = parse_uuid(&params.quote_id)?;
        let _ = parse_uuid(&params.org_id)?;
        let _ = parse_rfc3339_utc_seconds(&params.expires_at)?;

        let gross = Self::validate_quote_request(req)?;
        if !(OUTBOUND_MIN_ATOMIC_STELLAR..=OUTBOUND_MAX_ATOMIC_STELLAR).contains(&gross) {
            return Err(LayerZeroError::AmountOutOfRange {
                amount: gross,
                min: OUTBOUND_MIN_ATOMIC_STELLAR,
                max: OUTBOUND_MAX_ATOMIC_STELLAR,
            });
        }
        let shared = packet::ld_to_sd(gross)?;
        let minimum = i128::from(shared);
        if let Some(policy_min) = params.policy_minimum {
            if policy_min > minimum {
                return Err(LayerZeroError::MinAmountMismatch {
                    amount_ld: minimum,
                    min_amount_ld: policy_min,
                });
            }
        }
        let native_cap =
            compute_native_fee_cap(params.quoted_native_fee, params.policy_native_cap)?;

        let mut quote = Quote {
            capacity: None,
            id: params.quote_id.clone(),
            org_id: params.org_id.clone(),
            treasury_id: req.treasury_id.clone(),
            account_id: req.account_id.clone(),
            route: RouteId::OftStellarSepoliaOrblzV1,
            asset: ORBLZ_SOURCE_ASSET_ID.to_string(),
            gross: gross.to_string(),
            beneficiary: req.beneficiary.clone(),
            action: Action::Transfer,
            destination_asset: ORBLZ_DESTINATION_ASSET_ID.to_string(),
            fee: "0".to_string(),
            fee_cap: "0".to_string(),
            native_asset: STELLAR_NATIVE_ASSET_ID.to_string(),
            native_cap: native_cap.to_string(),
            minimum: minimum.to_string(),
            expires_at: params.expires_at.clone(),
            snapshot: "0x0000000000000000000000000000000000000000000000000000000000000000"
                .to_string(),
        };
        let snapshot_bytes = quote_hash(&quote)?;
        quote.snapshot = hex_encode_prefixed(&snapshot_bytes);
        Ok(quote)
    }

    pub fn validate_bound_intent(
        intent: &BoundIntent,
        now_timestamp: u64,
    ) -> Result<u64, LayerZeroError> {
        if intent.epoch == [0u8; 32] {
            return Err(LayerZeroError::InvalidRequest("epoch cannot be zero"));
        }
        if intent.network_hash != sha256(STELLAR_TESTNET_PASSPHRASE.as_bytes()) {
            return Err(LayerZeroError::InvalidRequest("network_hash mismatch"));
        }
        if intent.route != ROUTE_OFT_OUTBOUND {
            return Err(LayerZeroError::UnsupportedRoute);
        }
        if intent.chain_id != SEPOLIA_CHAIN_ID {
            return Err(LayerZeroError::WrongChainId(intent.chain_id));
        }
        if intent.source_asset != ORBLZ_SOURCE_ASSET_ID {
            return Err(LayerZeroError::UnsupportedAsset);
        }
        if intent.destination_asset != ORBLZ_DESTINATION_ASSET_ID {
            return Err(LayerZeroError::UnsupportedAsset);
        }
        if intent.action != 0 {
            return Err(LayerZeroError::UnsupportedAction);
        }
        validate_orblz_request(
            STELLAR_TESTNET_EID,
            SEPOLIA_EID,
            &intent.source_asset,
            "TRANSFER",
        )?;
        if intent.handler != [0u8; 20] {
            return Err(LayerZeroError::NonZeroHandler);
        }
        if intent.beneficiary == [0u8; 20] {
            return Err(LayerZeroError::InvalidAddress("beneficiary cannot be zero"));
        }
        if intent.nonce == [0u8; 32] {
            return Err(LayerZeroError::ZeroNonce);
        }
        if now_timestamp >= intent.deadline {
            return Err(LayerZeroError::ExpiredDeadline);
        }
        if intent.fee_cap != 0 {
            return Err(LayerZeroError::NonZeroTokenFee(intent.fee_cap));
        }
        if intent.native_cap <= 0 {
            return Err(LayerZeroError::InvalidNativeFee(
                "intent native_cap must be positive",
            ));
        }
        let shared = validate_route_amount(intent.gross)?;
        if intent.minimum != i128::from(shared) {
            return Err(LayerZeroError::MinAmountMismatch {
                amount_ld: i128::from(shared),
                min_amount_ld: intent.minimum,
            });
        }
        Ok(shared)
    }

    pub fn build_send_param_from_intent(
        intent: &BoundIntent,
        now_timestamp: u64,
    ) -> Result<OftSendParam, LayerZeroError> {
        let _ = Self::validate_bound_intent(intent, now_timestamp)?;
        Ok(OftSendParam {
            dst_eid: SEPOLIA_EID,
            to: evm_address_to_bytes32(&intent.beneficiary),
            amount_ld: intent.gross,
            min_amount_ld: intent.gross,
            extra_options: default_orbitra_lz_receive_options(),
            compose_msg: Vec::new(),
            oft_cmd: Vec::new(),
        })
    }

    pub fn validate_and_build_packet(
        cfg: &OftRouteConfig,
        param: &OftSendParam,
        fee: &OftMessagingFee,
        quoted_native_fee: i128,
        native_cap: i128,
        nonce: u64,
        enforce_route_bounds: bool,
    ) -> Result<Vec<u8>, LayerZeroError> {
        validate_and_build_packet(
            cfg,
            param,
            fee,
            quoted_native_fee,
            native_cap,
            nonce,
            enforce_route_bounds,
        )
    }
}

pub fn quote_hash(quote: &Quote) -> Result<[u8; 32], LayerZeroError> {
    let _ = parse_uuid(&quote.id)?;
    let _ = parse_uuid(&quote.org_id)?;
    let _ = parse_uuid(&quote.treasury_id)?;
    let _ = parse_uuid(&quote.account_id)?;
    let _ = parse_canonical_amount(&quote.gross)?;
    let _ = parse_canonical_amount(&quote.fee)?;
    let _ = parse_canonical_amount(&quote.fee_cap)?;
    let _ = parse_canonical_amount(&quote.native_cap)?;
    let _ = parse_canonical_amount(&quote.minimum)?;
    let _ = parse_rfc3339_utc_seconds(&quote.expires_at)?;
    let _ = parse_hex32(&quote.snapshot)?;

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

    let mut canonical = String::from("{");
    for (idx, (key, val)) in pairs.iter().enumerate() {
        if idx > 0 {
            canonical.push(',');
        }
        push_jcs_string(&mut canonical, key);
        canonical.push(':');
        push_jcs_string(&mut canonical, val);
    }
    canonical.push('}');

    let mut preimage = Vec::with_capacity(16 + canonical.len());
    preimage.extend_from_slice(b"ORBITRA/QUOTE/1\0");
    preimage.extend_from_slice(canonical.as_bytes());
    Ok(sha256(&preimage))
}

fn push_jcs_string(out: &mut String, s: &str) {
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

impl RailV1 for OftRail {
    async fn capabilities(&self) -> Result<Vec<RouteCapability>, DomainError> {
        Ok(Self::capabilities_fixture())
    }

    async fn quote(&self, _: QuoteRequest) -> Result<Quote, DomainError> {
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
#[path = "../../../tests/e04/E04-A.rs"]
mod e04_a_tests;

#[cfg(test)]
#[path = "../../../tests/e04/E04-P.rs"]
mod e04_p_tests;

#[cfg(test)]
#[path = "../../../tests/e04/E04-B.rs"]
mod e04_b_tests;
