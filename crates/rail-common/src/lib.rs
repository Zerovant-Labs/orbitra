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

#[derive(Clone, Debug, Eq, PartialEq)]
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
    CircleV2 { nonce: B32, attestation_hash: B32 },
    OftV2 { guid: B32, src_eid: u32, dst_eid: u32 },
    ItsV1 { command_id: B32, token_id: B32 },
}

#[derive(Clone, Debug)]
pub enum RailFact {
    Source(ChainTransaction),
    Message(ProviderMessage, Metadata),
    Credit(Receipt),
    Dispute(Incident),
}

pub trait RailV1: Send + Sync {
    fn capabilities(&self) -> impl Future<Output = Result<Vec<RouteCapability>, DomainError>> + Send;
    fn quote(&self, quote: QuoteRequest) -> impl Future<Output = Result<Quote, DomainError>> + Send;
    fn prepare(&self, intent: BoundIntent) -> impl Future<Output = Result<Prepared, DomainError>> + Send;
    fn observe(&self, tx: ChainTransaction) -> impl Future<Output = Result<Vec<RailFact>, DomainError>> + Send;
}

pub trait FundingV1: RailV1 {
    fn prepare_funding(&self, quote: Quote) -> impl Future<Output = Result<Prepared, DomainError>> + Send;
}

pub trait MintV1: RailV1 {
    fn prepare_mint(&self, message: ProviderMessage) -> impl Future<Output = Result<Prepared, DomainError>> + Send;
}
