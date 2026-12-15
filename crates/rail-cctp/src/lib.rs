use orbitra_rail_common::{BoundIntent, ChainTransaction, DomainError, Prepared, Quote,
    QuoteRequest, RailFact, RailV1, RouteCapability};

pub struct CircleRail;

impl RailV1 for CircleRail {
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

impl orbitra_rail_common::FundingV1 for CircleRail {
    async fn prepare_funding(&self, _: Quote) -> Result<Prepared, DomainError> {
        Err(DomainError::Unavailable)
    }
}

impl orbitra_rail_common::MintV1 for CircleRail {
    async fn prepare_mint(
        &self,
        _: orbitra_rail_common::ProviderMessage,
    ) -> Result<Prepared, DomainError> {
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
