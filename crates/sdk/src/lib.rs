use orbitra_rail_common::DomainError;

pub fn foundation_status() -> Result<(), DomainError> {
    Err(DomainError::Unavailable)
}

#[cfg(test)]
mod tests {
    #[test]
    fn foundation_reports_unavailable() {
        assert_eq!(orbitra_rail_common::DomainError::Unavailable.code(), "DEPENDENCY_UNAVAILABLE");
    }
}
