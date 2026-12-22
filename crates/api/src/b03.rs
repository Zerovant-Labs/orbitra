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
