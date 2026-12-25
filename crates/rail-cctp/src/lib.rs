pub mod message;
pub mod observe;
pub mod prepare;
pub mod rpc;

use message::{
    compute_fee_cap_message_units, decode_stellar_strkey, hex_encode_prefixed,
    message_fee_to_stellar_units, message_to_stellar_units, parse_canonical_amount,
    parse_evm_address, sha256, stellar_to_message_units, CctpError, StellarAddressKind,
    INBOUND_MAX_ATOMIC_SEPOLIA, INBOUND_MIN_ATOMIC_SEPOLIA, OUTBOUND_MAX_ATOMIC_STELLAR,
    OUTBOUND_MIN_ATOMIC_STELLAR, SEPOLIA_NATIVE_ASSET_ID, SEPOLIA_USDC_ASSET_ID,
    STELLAR_NATIVE_ASSET_ID, STELLAR_USDC_ASSET_ID,
};
use orbitra_rail_common::{
    Action, BoundIntent, ChainTransaction, DomainError, EvidenceLevel, FundingV1, MintV1,
    NetworkId, Prepared, ProviderMessage, Quote, QuoteRequest, RailFact, RailV1, RouteCapability,
    RouteId,
};

pub const CCTP_CAPABILITY_CHECKED_AT: &str = "2026-12-15T00:00:00Z";
pub const CCTP_DISABLED_REASON: &str =
    "Awaiting testnet evidence (B01); route disabled in LOCAL mode";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QuoteFixtureParams {
    pub quote_id: String,
    pub org_id: String,
    pub fee_message_units: u64,
    pub policy_fee_cap_source: Option<i128>,
    pub policy_minimum: Option<i128>,
    pub native_cap: i128,
    pub expires_at: String,
}

/// Longest age of a health probe that may still count; older or absent probes are Unknown.
pub const CCTP_HEALTH_MAX_AGE_SECS: u64 = 300;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RouteHealth {
    Healthy,
    Unhealthy,
    Unknown,
}

pub struct CircleRail;

impl CircleRail {
    pub fn capabilities_fixture() -> Vec<RouteCapability> {
        vec![
            RouteCapability {
                route: RouteId::CctpStellarSepoliaUsdcV1,
                source: NetworkId::StellarTestnet,
                destination: NetworkId::Eip15511155111,
                asset: STELLAR_USDC_ASSET_ID.to_string(),
                destination_asset: SEPOLIA_USDC_ASSET_ID.to_string(),
                actions: vec![Action::ReferenceDeposit],
                evidence: EvidenceLevel::DocVerified,
                available: false,
                reason: CCTP_DISABLED_REASON.to_string(),
                checked_at: CCTP_CAPABILITY_CHECKED_AT.to_string(),
            },
            RouteCapability {
                route: RouteId::CctpSepoliaStellarUsdcV1,
                source: NetworkId::Eip15511155111,
                destination: NetworkId::StellarTestnet,
                asset: SEPOLIA_USDC_ASSET_ID.to_string(),
                destination_asset: STELLAR_USDC_ASSET_ID.to_string(),
                actions: vec![Action::Transfer],
                evidence: EvidenceLevel::DocVerified,
                available: false,
                reason: CCTP_DISABLED_REASON.to_string(),
                checked_at: CCTP_CAPABILITY_CHECKED_AT.to_string(),
            },
        ]
    }

    /// Stale, absent or future-dated probes are Unknown, never Healthy.
    pub fn route_health(probe: Option<(bool, u64)>, now_secs: u64) -> RouteHealth {
        match probe {
            Some((ok, at)) if at <= now_secs && now_secs - at <= CCTP_HEALTH_MAX_AGE_SECS => {
                if ok {
                    RouteHealth::Healthy
                } else {
                    RouteHealth::Unhealthy
                }
            }
            _ => RouteHealth::Unknown,
        }
    }

    /// Directional capability is usable only when declared available and currently Healthy.
    pub fn usable(cap: &RouteCapability, health: RouteHealth) -> bool {
        cap.available && health == RouteHealth::Healthy
    }

    /// Only the two CCTP routes exist; LayerZero, Axelar and any other route is unsupported.
    pub fn require_cctp_route(route: &RouteId) -> Result<(), CctpError> {
        match route {
            RouteId::CctpStellarSepoliaUsdcV1 | RouteId::CctpSepoliaStellarUsdcV1 => Ok(()),
            _ => Err(CctpError::UnsupportedRoute),
        }
    }

    pub fn validate_quote_request(req: &QuoteRequest) -> Result<i128, CctpError> {
        Self::require_cctp_route(&req.route)?;
        let gross = parse_canonical_amount(&req.gross)?;
        match req.route {
            RouteId::CctpStellarSepoliaUsdcV1 => {
                if req.asset != STELLAR_USDC_ASSET_ID {
                    return Err(CctpError::UnsupportedAsset);
                }
                if req.action != Action::ReferenceDeposit {
                    return Err(CctpError::UnsupportedAction);
                }
                let beneficiary = parse_evm_address(&req.beneficiary)?;
                if beneficiary == [0u8; 20] {
                    return Err(CctpError::InvalidAddress("beneficiary must not be zero"));
                }
                let _ = stellar_to_message_units(gross)?;
                if !(OUTBOUND_MIN_ATOMIC_STELLAR..=OUTBOUND_MAX_ATOMIC_STELLAR).contains(&gross) {
                    return Err(CctpError::AmountOutOfRange {
                        amount: gross,
                        min: OUTBOUND_MIN_ATOMIC_STELLAR,
                        max: OUTBOUND_MAX_ATOMIC_STELLAR,
                    });
                }
                Ok(gross)
            }
            RouteId::CctpSepoliaStellarUsdcV1 => {
                if req.asset != SEPOLIA_USDC_ASSET_ID {
                    return Err(CctpError::UnsupportedAsset);
                }
                if req.action != Action::Transfer {
                    return Err(CctpError::UnsupportedAction);
                }
                let _ =
                    decode_stellar_strkey(&req.beneficiary, Some(StellarAddressKind::Contract))?;
                if gross <= 0 {
                    return Err(CctpError::NonPositiveAmount);
                }
                if !(INBOUND_MIN_ATOMIC_SEPOLIA..=INBOUND_MAX_ATOMIC_SEPOLIA).contains(&gross) {
                    return Err(CctpError::AmountOutOfRange {
                        amount: gross,
                        min: INBOUND_MIN_ATOMIC_SEPOLIA,
                        max: INBOUND_MAX_ATOMIC_SEPOLIA,
                    });
                }
                let gross_u64 = u64::try_from(gross).map_err(|_| CctpError::AmountOverflow)?;
                let _ = message_to_stellar_units(gross_u64)?;
                Ok(gross)
            }
            RouteId::OftStellarSepoliaOrblzV1 | RouteId::ItsStellarSepoliaOrbaxV1 => {
                Err(CctpError::UnsupportedRoute)
            }
        }
    }

    pub fn quote_fixture(
        &self,
        req: &QuoteRequest,
        params: &QuoteFixtureParams,
    ) -> Result<Quote, CctpError> {
        let gross = Self::validate_quote_request(req)?;
        if params.native_cap < 0 {
            return Err(CctpError::InvalidAmountFormat);
        }
        match req.route {
            RouteId::CctpStellarSepoliaUsdcV1 => {
                let gross_msg = stellar_to_message_units(gross)?;
                if params.fee_message_units >= gross_msg {
                    return Err(CctpError::FeeExceedsGross {
                        fee: params.fee_message_units,
                        gross: gross_msg,
                    });
                }
                let policy_fee_cap_msg = match params.policy_fee_cap_source {
                    Some(cap) => Some(message::stellar_fee_to_message_units(cap)?),
                    None => None,
                };
                let fee_cap_msg =
                    compute_fee_cap_message_units(params.fee_message_units, policy_fee_cap_msg)?;
                if fee_cap_msg >= gross_msg {
                    return Err(CctpError::FeeExceedsGross {
                        fee: fee_cap_msg,
                        gross: gross_msg,
                    });
                }
                let fee_source = message_fee_to_stellar_units(params.fee_message_units)?;
                let fee_cap_source = message_fee_to_stellar_units(fee_cap_msg)?;
                let guaranteed_net_msg = i128::from(gross_msg - fee_cap_msg);
                if let Some(policy_min) = params.policy_minimum {
                    if policy_min <= 0 {
                        return Err(CctpError::NonPositiveAmount);
                    }
                    if guaranteed_net_msg < policy_min {
                        return Err(CctpError::NetBelowMinimum {
                            net: guaranteed_net_msg as u128,
                            minimum: policy_min as u128,
                        });
                    }
                }
                let quote_no_snap = Quote {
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
                    destination_asset: SEPOLIA_USDC_ASSET_ID.to_string(),
                    fee: fee_source.to_string(),
                    fee_cap: fee_cap_source.to_string(),
                    native_asset: STELLAR_NATIVE_ASSET_ID.to_string(),
                    native_cap: params.native_cap.to_string(),
                    minimum: guaranteed_net_msg.to_string(),
                    expires_at: params.expires_at.clone(),
                    snapshot: String::new(),
                };
                let snapshot = quote_snapshot_digest(&quote_no_snap);
                Ok(Quote {
                    snapshot,
                    ..quote_no_snap
                })
            }
            RouteId::CctpSepoliaStellarUsdcV1 => {
                let gross_msg = u64::try_from(gross).map_err(|_| CctpError::AmountOverflow)?;
                if params.fee_message_units >= gross_msg {
                    return Err(CctpError::FeeExceedsGross {
                        fee: params.fee_message_units,
                        gross: gross_msg,
                    });
                }
                let policy_fee_cap_msg = match params.policy_fee_cap_source {
                    Some(cap) => {
                        if cap < 0 {
                            return Err(CctpError::InvalidAmountFormat);
                        }
                        Some(u64::try_from(cap).map_err(|_| CctpError::AmountOverflow)?)
                    }
                    None => None,
                };
                let fee_cap_msg =
                    compute_fee_cap_message_units(params.fee_message_units, policy_fee_cap_msg)?;
                if fee_cap_msg >= gross_msg {
                    return Err(CctpError::FeeExceedsGross {
                        fee: fee_cap_msg,
                        gross: gross_msg,
                    });
                }
                let guaranteed_net_stellar = message_to_stellar_units(gross_msg - fee_cap_msg)?;
                if let Some(policy_min) = params.policy_minimum {
                    if policy_min <= 0 {
                        return Err(CctpError::NonPositiveAmount);
                    }
                    if policy_min % 10 != 0 {
                        return Err(CctpError::SeventhDigitDust(policy_min));
                    }
                    if guaranteed_net_stellar < policy_min {
                        return Err(CctpError::NetBelowMinimum {
                            net: guaranteed_net_stellar as u128,
                            minimum: policy_min as u128,
                        });
                    }
                }
                let quote_no_snap = Quote {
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
                    destination_asset: STELLAR_USDC_ASSET_ID.to_string(),
                    fee: params.fee_message_units.to_string(),
                    fee_cap: fee_cap_msg.to_string(),
                    native_asset: SEPOLIA_NATIVE_ASSET_ID.to_string(),
                    native_cap: params.native_cap.to_string(),
                    minimum: guaranteed_net_stellar.to_string(),
                    expires_at: params.expires_at.clone(),
                    snapshot: String::new(),
                };
                let snapshot = quote_snapshot_digest(&quote_no_snap);
                Ok(Quote {
                    snapshot,
                    ..quote_no_snap
                })
            }
            RouteId::OftStellarSepoliaOrblzV1 | RouteId::ItsStellarSepoliaOrbaxV1 => {
                Err(CctpError::UnsupportedRoute)
            }
        }
    }
}

fn quote_snapshot_digest(quote: &Quote) -> String {
    let mut preimage = Vec::new();
    preimage.extend_from_slice(b"ORBITRA/QUOTE/1\0");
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
    for field in [
        quote.id.as_str(),
        quote.org_id.as_str(),
        quote.treasury_id.as_str(),
        quote.account_id.as_str(),
        route_str,
        quote.asset.as_str(),
        quote.gross.as_str(),
        quote.beneficiary.as_str(),
        action_str,
        quote.destination_asset.as_str(),
        quote.fee.as_str(),
        quote.fee_cap.as_str(),
        quote.native_asset.as_str(),
        quote.native_cap.as_str(),
        quote.minimum.as_str(),
        quote.expires_at.as_str(),
    ] {
        let len = field.len() as u32;
        preimage.extend_from_slice(&len.to_be_bytes());
        preimage.extend_from_slice(field.as_bytes());
    }
    hex_encode_prefixed(&sha256(&preimage))
}

impl RailV1 for CircleRail {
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

impl FundingV1 for CircleRail {
    async fn prepare_funding(&self, _: Quote) -> Result<Prepared, DomainError> {
        Err(DomainError::Unavailable)
    }
}

impl MintV1 for CircleRail {
    async fn prepare_mint(&self, _: ProviderMessage) -> Result<Prepared, DomainError> {
        Err(DomainError::Unavailable)
    }
}

#[cfg(test)]
#[path = "../../../tests/e03/E03-A.rs"]
mod e03_a_tests;

#[cfg(test)]
#[path = "../../../tests/e03/E03-P.rs"]
mod e03_p_tests;

#[cfg(test)]
#[path = "../../../tests/e03/E03-B.rs"]
mod e03_b_tests;
