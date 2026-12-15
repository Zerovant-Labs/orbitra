use orbitra_rail_common::{BoundIntent, ChainTransaction, DomainError, Prepared, Quote,
    QuoteRequest, RailFact, RailV1, RouteCapability};

pub struct OftRail;

impl RailV1 for OftRail {
    async fn capabilities(&self) -> Result<Vec<RouteCapability>, DomainError> {
        Err(DomainError::Unavailable)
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
mod tests {
    #[test]
    fn foundation_reports_unavailable() {
        assert_eq!(orbitra_rail_common::DomainError::Unavailable.code(), "DEPENDENCY_UNAVAILABLE");
    }
}
