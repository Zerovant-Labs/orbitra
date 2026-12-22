//! R4 risk controls (T-RISK02..15). Pure decision functions over integer smallest units.
//! Status: decision library, tested locally; not yet called from an API handler (wiring needs
//! the policy/intents modules, outside this lane's task diff). Fail closed: unknown input blocks.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

/// Why a request was refused. `detail` names the exact limiting constraint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Denial {
    pub code: &'static str,
    pub subject: String,
    pub used: u128,
    pub requested: u128,
    pub limit: u128,
}

fn within(subject: &str, code: &'static str, used: u128, requested: u128, limit: u128) -> Result<(), Denial> {
    // checked_add: an overflow is a denial, never a wrap into "room".
    match used.checked_add(requested) {
        Some(total) if total <= limit => Ok(()),
        _ => Err(Denial { code, subject: subject.to_owned(), used, requested, limit }),
    }
}

// ---- RISK-02: outstanding cap per route -------------------------------------------------------

/// Consumption of a route's outstanding cap. Only a proven resolution frees it: a lost response,
/// unknown submission or unresolved dispatch keeps counting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Open,
    Unresolved,
    ProvenResolved,
}

#[derive(Debug, Clone)]
pub struct Consumption {
    pub intent_id: String,
    pub amount: u128,
    pub resolution: Resolution,
}

pub fn outstanding(items: &[Consumption]) -> u128 {
    items
        .iter()
        .filter(|c| c.resolution != Resolution::ProvenResolved)
        .fold(0u128, |a, c| a.saturating_add(c.amount))
}

pub fn route_cap_check(route: &str, cap: u128, items: &[Consumption], requested: u128) -> Result<(), Denial> {
    within(route, "ROUTE_OUTSTANDING_CAP", outstanding(items), requested, cap)
}

// ---- RISK-03 / RISK-04: network and provider exposure ------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    provider: String,
    route: String,
    network: String,
    amount: u128,
    released_by: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum BookError {
    /// Same intent seen again with different provider, route, network or amount.
    Conflict,
    UnknownIntent,
}

/// Unique-intent exposure book. Keyed by intent id so a second provider's view of the same intent,
/// a replayed observation or a duplicate receipt never counts twice.
#[derive(Debug, Default, Clone)]
pub struct ExposureBook {
    entries: BTreeMap<String, Entry>,
}

impl ExposureBook {
    pub fn record(&mut self, intent: &str, provider: &str, route: &str, network: &str, amount: u128) -> Result<(), BookError> {
        let new = Entry {
            provider: provider.to_owned(),
            route: route.to_owned(),
            network: network.to_owned(),
            amount,
            released_by: None,
        };
        match self.entries.get(intent) {
            None => {
                self.entries.insert(intent.to_owned(), new);
                Ok(())
            }
            Some(old)
                if old.provider == new.provider
                    && old.route == new.route
                    && old.network == new.network
                    && old.amount == new.amount =>
            {
                Ok(())
            }
            Some(_) => Err(BookError::Conflict),
        }
    }

    /// Release on the first verified receipt. Returns true only when this call freed exposure;
    /// a duplicate receipt (same or different receipt id) frees nothing more.
    pub fn release(&mut self, intent: &str, receipt_id: &str) -> Result<bool, BookError> {
        let e = self.entries.get_mut(intent).ok_or(BookError::UnknownIntent)?;
        if e.released_by.is_some() {
            return Ok(false);
        }
        e.released_by = Some(receipt_id.to_owned());
        Ok(true)
    }

    fn sum(&self, keep: impl Fn(&Entry) -> bool) -> u128 {
        self.entries
            .values()
            .filter(|e| e.released_by.is_none() && keep(e))
            .fold(0u128, |a, e| a.saturating_add(e.amount))
    }

    pub fn network_exposure(&self, network: &str) -> u128 {
        self.sum(|e| e.network == network)
    }

    /// Provider exposure across all its routes.
    pub fn provider_exposure(&self, provider: &str) -> u128 {
        self.sum(|e| e.provider == provider)
    }

    pub fn route_exposure(&self, route: &str) -> u128 {
        self.sum(|e| e.route == route)
    }
}

pub fn network_cap_check(book: &ExposureBook, network: &str, cap: u128, requested: u128) -> Result<(), Denial> {
    within(network, "NETWORK_EXPOSURE_CAP", book.network_exposure(network), requested, cap)
}

/// Denial names the provider id, used, requested and limit.
pub fn provider_ceiling_check(book: &ExposureBook, provider: &str, ceiling: u128, requested: u128) -> Result<(), Denial> {
    within(provider, "PROVIDER_CEILING", book.provider_exposure(provider), requested, ceiling)
}
