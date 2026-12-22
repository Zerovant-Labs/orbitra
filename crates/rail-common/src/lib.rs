use std::future::Future;

mod wire;
pub use wire::*;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DomainError {
    Unavailable,
}

impl DomainError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Unavailable => "DEPENDENCY_UNAVAILABLE",
        }
    }
}

impl std::fmt::Display for DomainError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for DomainError {}

pub type B32 = [u8; 32];

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BoundIntent {
    pub epoch: B32,
    pub org: [u8; 16],
    pub treasury: Address,
    pub network_hash: B32,
    pub version: u32,
    pub policy_hash: B32,
    pub proposer: Address,
    pub grant_id: B32,
    pub route: u32,
    pub chain_id: u64,
    pub source_asset: AssetId,
    pub destination_asset: AssetId,
    pub gross: i128,
    pub beneficiary: [u8; 20],
    pub action: u32,
    pub handler: [u8; 20],
    pub minimum: i128,
    pub fee_cap: i128,
    pub native_cap: i128,
    pub quote_hash: B32,
    pub nonce: B32,
    pub deadline: u64,
}

#[derive(Clone, Debug)]
pub enum Metadata {
    CircleV2 {
        nonce: B32,
        attestation_hash: B32,
    },
    OftV2 {
        guid: B32,
        src_eid: u32,
        dst_eid: u32,
    },
    ItsV1 {
        command_id: B32,
        token_id: B32,
    },
}

#[derive(Clone, Debug)]
pub enum RailFact {
    Source(ChainTransaction),
    Message(ProviderMessage, Metadata),
    Credit(Receipt),
    Dispute(Incident),
}

pub trait RailV1: Send + Sync {
    fn capabilities(
        &self,
    ) -> impl Future<Output = Result<Vec<RouteCapability>, DomainError>> + Send;
    fn quote(&self, quote: QuoteRequest)
        -> impl Future<Output = Result<Quote, DomainError>> + Send;
    fn prepare(
        &self,
        intent: BoundIntent,
    ) -> impl Future<Output = Result<Prepared, DomainError>> + Send;
    fn observe(
        &self,
        tx: ChainTransaction,
    ) -> impl Future<Output = Result<Vec<RailFact>, DomainError>> + Send;
}

pub trait FundingV1: RailV1 {
    fn prepare_funding(
        &self,
        quote: Quote,
    ) -> impl Future<Output = Result<Prepared, DomainError>> + Send;
}

pub trait MintV1: RailV1 {
    fn prepare_mint(
        &self,
        message: ProviderMessage,
    ) -> impl Future<Output = Result<Prepared, DomainError>> + Send;
}

/// Report the proven destination transaction right before the credit it carries; no credit, no
/// fact. Its fee is paid by the relayer, never by the treasury, so it is zero here.
pub fn insert_destination_tx(
    facts: &mut Vec<RailFact>,
    source: &ChainTransaction,
    tx_hash: &str,
    height: u64,
    block_hash: &str,
) {
    if let Some(i) = facts.iter().position(|f| matches!(f, RailFact::Credit(_))) {
        facts.insert(
            i,
            RailFact::Source(ChainTransaction {
                id: tx_hash.to_owned(),
                org_id: source.org_id.clone(),
                network: NetworkId::Eip15511155111,
                tx_hash: tx_hash.to_owned(),
                height: height.to_string(),
                block_hash: block_hash.to_owned(),
                result: Outcome::Confirmed,
                fee_asset: "eip155:11155111/native/ETH".to_owned(),
                fee: "0".to_owned(),
                observed_at: source.observed_at.clone(),
            }),
        );
    }
}

/// The receipt block is at or below the finalized head and is the canonical block at its height.
pub fn evm_block_finalized(
    height: u64,
    block_hash: &str,
    finalized_head: u64,
    canonical_hash: &str,
) -> bool {
    height <= finalized_head
        && !block_hash.is_empty()
        && block_hash.eq_ignore_ascii_case(canonical_hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_error_and_wire_types_preserve_canonical_variants() {
        let err = DomainError::Unavailable;
        assert_eq!(err.code(), "DEPENDENCY_UNAVAILABLE");
        assert_eq!(err.to_string(), "DEPENDENCY_UNAVAILABLE");

        let routes = [
            RouteId::CctpStellarSepoliaUsdcV1,
            RouteId::CctpSepoliaStellarUsdcV1,
            RouteId::OftStellarSepoliaOrblzV1,
            RouteId::ItsStellarSepoliaOrbaxV1,
        ];
        assert_eq!(routes.len(), 4);
        assert_ne!(routes[0], routes[1]);
        assert_ne!(NetworkId::StellarTestnet, NetworkId::Eip15511155111);
        assert_ne!(Action::Transfer, Action::ReferenceDeposit);
        assert_ne!(Role::Admin, Role::Agent);

        let intent = BoundIntent {
            epoch: [1u8; 32],
            org: [2u8; 16],
            treasury: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF".to_string(),
            network_hash: [3u8; 32],
            version: 1,
            policy_hash: [4u8; 32],
            proposer: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF".to_string(),
            grant_id: [5u8; 32],
            route: 1,
            chain_id: 11155111,
            source_asset: "USDC".to_string(),
            destination_asset: "USDC".to_string(),
            gross: 1_000_000,
            beneficiary: [6u8; 20],
            action: 1,
            handler: [7u8; 20],
            minimum: 990_000,
            fee_cap: 10_000,
            native_cap: 1_000_000_000_000_000,
            quote_hash: [8u8; 32],
            nonce: [9u8; 32],
            deadline: 1_900_000_000,
        };
        assert_eq!(intent.clone(), intent);

        let meta = Metadata::OftV2 {
            guid: [0xau8; 32],
            src_eid: 40600,
            dst_eid: 40161,
        };
        if let Metadata::OftV2 {
            src_eid, dst_eid, ..
        } = meta
        {
            assert_eq!((src_eid, dst_eid), (40600, 40161));
        } else {
            panic!("expected OftV2 metadata");
        }
    }
}

/// Receipt as served by GET receipt: the v1 fields plus the additive per-leg evidence.
/// Absent `legs` keeps the v1 shape byte for byte.
#[derive(Clone, Debug, serde::Serialize)]
pub struct ReceiptView<'a> {
    #[serde(flatten)]
    pub receipt: &'a Receipt,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legs: Option<&'a [ReceiptLeg]>,
}

/// Completeness gate: at least one leg, and every leg carries identity, beneficiary and destination finality
/// (never UNKNOWN). Mirrors `orbitra_settlement::receipt_legs_complete`.
pub fn receipt_legs_complete(legs: &[ReceiptLeg]) -> bool {
    !legs.is_empty()
        && legs.len() <= MAX_PLAN_LEGS
        && legs.iter().all(|l| {
            !l.leg_id.is_empty()
                && !l.beneficiary.is_empty()
                && l.finality != ReceiptLegFinality::Unknown
        })
}

pub const MAX_PLAN_LEGS: usize = 5;

fn canonical_u128(s: &str) -> Option<u128> {
    (s == "0" || !s.starts_with('0'))
        .then(|| s.parse().ok())
        .flatten()
}

/// Leg allocation rules, matching `IntentV2` deny rules: positions 0..n, exactly one of fixed/bps per leg,
/// bps legs sum to 10000, fixed legs plus `fees` fit inside `gross`. Returns the stable error code.
pub fn validate_legs(legs: &[Leg], gross: u128, fees: u128) -> Result<(), &'static str> {
    if legs.is_empty() || legs.len() > MAX_PLAN_LEGS {
        return Err("INVALID_REQUEST");
    }
    let (mut bps_sum, mut fixed_sum, mut any_bps) = (0u32, 0u128, false);
    for (i, l) in legs.iter().enumerate() {
        if usize::try_from(l.position) != Ok(i) {
            return Err("INVALID_REQUEST");
        }
        match (&l.fixed, l.bps) {
            (Some(f), None) => match canonical_u128(f) {
                Some(v) if v > 0 => {
                    fixed_sum = fixed_sum.checked_add(v).ok_or("LEG_SUM_OVERFLOW")?;
                }
                _ => return Err("ZERO_LEG_VALUE"),
            },
            (None, Some(b)) if (1..=10_000).contains(&b) => {
                any_bps = true;
                bps_sum += b;
            }
            _ => return Err("INVALID_REQUEST"),
        }
        if canonical_u128(&l.minimum).is_none() {
            return Err("INVALID_REQUEST");
        }
    }
    if any_bps && bps_sum != 10_000 {
        return Err("LEG_BPS_SUM");
    }
    if fixed_sum.checked_add(fees).is_none_or(|t| t > gross) {
        return Err("LEG_FIXED_EXCEEDS_GROSS");
    }
    Ok(())
}

#[cfg(test)]
mod leg_tests {
    use super::*;

    fn leg(p: u32, fixed: Option<&str>, bps: Option<u32>) -> Leg {
        Leg {
            position: p,
            beneficiary: "G".into(),
            payee_version_id: "x".into(),
            minimum: "1".into(),
            fixed: fixed.map(Into::into),
            bps,
        }
    }

    #[test]
    fn receipt_leg_gate() {
        let mut l = ReceiptLeg {
            leg_id: "0x1".into(),
            beneficiary: "G".into(),
            net: "1".into(),
            scale: 6,
            asset: "a".into(),
            state: ReceiptLegState::Funded,
            finality: ReceiptLegFinality::Final,
            attempt: 0,
        };
        assert!(receipt_legs_complete(std::slice::from_ref(&l)));
        assert!(!receipt_legs_complete(&[]));
        l.finality = ReceiptLegFinality::Unknown;
        assert!(!receipt_legs_complete(&[l]));
    }

    #[test]
    fn leg_rules() {
        let ok = [leg(0, None, Some(6000)), leg(1, None, Some(4000))];
        assert_eq!(validate_legs(&ok, 100, 1), Ok(()));
        assert_eq!(
            validate_legs(&[leg(0, None, Some(9999))], 100, 0),
            Err("LEG_BPS_SUM")
        );
        assert_eq!(
            validate_legs(&[leg(0, Some("100"), None)], 100, 1),
            Err("LEG_FIXED_EXCEEDS_GROSS")
        );
        assert_eq!(
            validate_legs(&[leg(0, Some("5"), Some(1))], 100, 0),
            Err("INVALID_REQUEST")
        );
        assert_eq!(
            validate_legs(&[leg(1, Some("5"), None)], 100, 0),
            Err("INVALID_REQUEST")
        );
        assert_eq!(
            validate_legs(&[leg(0, Some("0"), None)], 100, 0),
            Err("ZERO_LEG_VALUE")
        );
    }
}
