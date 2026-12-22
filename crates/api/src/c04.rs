//! R4 recurring, payroll, ERP and webhook rules (T-B2B11, 12, 16, T-REL14). Pure rules over typed
//! inputs, tested locally; not yet called from an API handler and not persisted (C04-service does
//! both). No function here dispatches a payment or sends a webhook.
#![allow(dead_code)]

use crate::b08::digest;
use std::collections::BTreeSet;

// ---- B2B-11: recurring proposals ----------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub supplier_id: String,
    pub payee_version: u32,
    pub asset: String,
    pub amount: u128,
    pub maker: String,
}

/// Facts read again for this period. `None` means the read failed, which refuses the proposal.
#[derive(Debug, Clone, Default)]
pub struct CycleFacts {
    pub supplier_active: Option<bool>,
    /// Version of the currently verified payee.
    pub verified_payee_version: Option<u32>,
    pub available: Option<u128>,
    pub approval_threshold: Option<u32>,
    pub eligible_approvers: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CycleRefusal {
    SupplierNotActive,
    PayeeChanged,
    InsufficientFunding,
    QuorumUnreachable,
}

/// A proposal waiting for fresh approvals. It carries no approval from an earlier period and there
/// is no dispatch path from here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    /// Deterministic per schedule and period, so storage can enforce one proposal per period.
    pub id: [u8; 32],
    pub due: u64,
    pub terms: Template,
    /// Earlier periods that passed unhandled. They are reported and never proposed later.
    pub missed_periods: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cycle {
    Proposed(Proposal),
    Skipped { due: u64 },
    NothingDue,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipError {
    AlreadySkipped,
    NoPeriodLeft,
    Stopped,
}

#[derive(Debug, Clone)]
pub struct Recurring {
    id: String,
    terms: Template,
    /// Period starts in UTC seconds. An explicit list covers any calendar rule and always ends.
    due: Vec<u64>,
    handled: Option<usize>,
    skip: Option<usize>,
    stopped: bool,
}

impl Recurring {
    /// None for a zero amount, or dates that are empty or not strictly ascending.
    pub fn new(id: &str, terms: Template, due: Vec<u64>) -> Option<Self> {
        let ok = terms.amount > 0 && !due.is_empty() && due.windows(2).all(|w| w[0] < w[1]);
        ok.then(|| Self {
            id: id.to_owned(),
            terms,
            due,
            handled: None,
            skip: None,
            stopped: false,
        })
    }

    fn current(&self, now: u64) -> Option<usize> {
        self.due.partition_point(|d| *d <= now).checked_sub(1)
    }

    /// Skip the next period that has no proposal yet. Returns its start for confirmation.
    pub fn skip_next(&mut self, now: u64) -> Result<u64, SkipError> {
        if self.stopped {
            return Err(SkipError::Stopped);
        }
        let next = self
            .handled
            .map_or(0, |h| h + 1)
            .max(self.current(now).unwrap_or(0));
        let due = *self.due.get(next).ok_or(SkipError::NoPeriodLeft)?;
        if self.skip == Some(next) {
            return Err(SkipError::AlreadySkipped);
        }
        self.skip = Some(next);
        Ok(due)
    }

    /// Permanent. A new schedule needs a new review.
    pub fn stop(&mut self) {
        self.stopped = true;
    }

    /// Evaluate the current period. A refusal leaves the period open, so a later call may succeed
    /// after the cause is fixed.
    pub fn tick(&mut self, now: u64, facts: &CycleFacts) -> Result<Cycle, CycleRefusal> {
        if self.stopped {
            return Ok(Cycle::Stopped);
        }
        let Some(cur) = self.current(now).filter(|c| self.handled < Some(*c)) else {
            return Ok(Cycle::NothingDue);
        };
        let due = self.due[cur];
        if self.skip == Some(cur) {
            self.handled = Some(cur);
            self.skip = None;
            return Ok(Cycle::Skipped { due });
        }
        self.recheck(facts)?;
        let missed_periods = cur - self.handled.map_or(0, |h| h + 1);
        self.handled = Some(cur);
        Ok(Cycle::Proposed(Proposal {
            id: digest(
                "orbitra/recurring-proposal/v1",
                &[self.id.as_bytes(), &due.to_be_bytes()],
            ),
            due,
            terms: self.terms.clone(),
            missed_periods,
        }))
    }

    fn recheck(&self, f: &CycleFacts) -> Result<(), CycleRefusal> {
        if f.supplier_active != Some(true) {
            return Err(CycleRefusal::SupplierNotActive);
        }
        if f.verified_payee_version != Some(self.terms.payee_version) {
            return Err(CycleRefusal::PayeeChanged);
        }
        if f.available.is_none_or(|a| a < self.terms.amount) {
            return Err(CycleRefusal::InsufficientFunding);
        }
        // The maker cannot approve, so they do not count toward a reachable quorum.
        let approvers = f
            .eligible_approvers
            .iter()
            .filter(|a| **a != self.terms.maker)
            .count();
        if f.approval_threshold
            .is_none_or(|t| t == 0 || approvers < t as usize)
        {
            return Err(CycleRefusal::QuorumUnreachable);
        }
        Ok(())
    }
}

// ---- B2B-12: role-isolated payroll --------------------------------------------------------------

/// Amounts are smallest units of the run's single asset. No `Debug` output shows an amount or a name.
#[derive(Clone, PartialEq, Eq)]
pub struct PayRow {
    pub employee_id: String,
    pub gross: u128,
    pub deductions: u128,
    pub net: u128,
}

impl std::fmt::Debug for PayRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PayRow{redacted}")
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct PayrollSummary {
    pub employees: usize,
    pub gross: u128,
    pub deductions: u128,
    pub net: u128,
}

impl std::fmt::Debug for PayrollSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PayrollSummary{redacted}")
    }
}

/// Who asks. The service builds this from the session and stored rights, never from the request.
pub enum Viewer<'a> {
    Employee {
        employee_id: &'a str,
    },
    Administrator {
        permitted: &'a BTreeSet<String>,
        may_export: bool,
    },
}

/// One answer for every denied or unknown read, so a caller cannot probe which employees exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayrollRefused;

/// Row numbers start at 1. No amount or name appears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayrollInvalid {
    Empty,
    BadRow(usize),
    DuplicateEmployee(usize),
    TotalOverflow,
}

pub struct PayrollRun {
    rows: Vec<PayRow>,
}

impl std::fmt::Debug for PayrollRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PayrollRun{redacted}")
    }
}

fn sum_rows<'a>(mut rows: impl Iterator<Item = &'a PayRow>) -> Option<PayrollSummary> {
    let zero = PayrollSummary {
        employees: 0,
        gross: 0,
        deductions: 0,
        net: 0,
    };
    rows.try_fold(zero, |s, r| {
        Some(PayrollSummary {
            employees: s.employees + 1,
            gross: s.gross.checked_add(r.gross)?,
            deductions: s.deductions.checked_add(r.deductions)?,
            net: s.net.checked_add(r.net)?,
        })
    })
}

impl PayrollRun {
    pub fn new(rows: Vec<PayRow>) -> Result<Self, PayrollInvalid> {
        if rows.is_empty() {
            return Err(PayrollInvalid::Empty);
        }
        let mut seen = BTreeSet::new();
        for (i, r) in rows.iter().enumerate() {
            let net = r.gross.checked_sub(r.deductions);
            if r.employee_id.is_empty() || r.net == 0 || net != Some(r.net) {
                return Err(PayrollInvalid::BadRow(i + 1));
            }
            if !seen.insert(r.employee_id.as_str()) {
                return Err(PayrollInvalid::DuplicateEmployee(i + 1));
            }
        }
        sum_rows(rows.iter()).ok_or(PayrollInvalid::TotalOverflow)?;
        Ok(Self { rows })
    }

    /// An employee reads their own payslip only. An administrator gets totals, not payslips.
    pub fn payslip(
        &self,
        viewer: &Viewer<'_>,
        employee_id: &str,
    ) -> Result<&PayRow, PayrollRefused> {
        match viewer {
            Viewer::Employee { employee_id: own } if *own == employee_id => self
                .rows
                .iter()
                .find(|r| r.employee_id == employee_id)
                .ok_or(PayrollRefused),
            _ => Err(PayrollRefused),
        }
    }

    fn permitted(&self, permitted: &BTreeSet<String>) -> Vec<&PayRow> {
        self.rows
            .iter()
            .filter(|r| permitted.contains(&r.employee_id))
            .collect()
    }

    pub fn summary(&self, viewer: &Viewer<'_>) -> Result<PayrollSummary, PayrollRefused> {
        let Viewer::Administrator { permitted, .. } = viewer else {
            return Err(PayrollRefused);
        };
        sum_rows(self.permitted(permitted).into_iter())
            .filter(|s| s.employees > 0)
            .ok_or(PayrollRefused)
    }

    /// Row export needs the separate export right and still covers permitted rows only.
    pub fn export(&self, viewer: &Viewer<'_>) -> Result<Vec<&PayRow>, PayrollRefused> {
        match viewer {
            Viewer::Administrator {
                permitted,
                may_export: true,
            } => Ok(self.permitted(permitted)),
            _ => Err(PayrollRefused),
        }
    }
}

impl PayrollSummary {
    /// True only when finalized debits for these employees equal the net total exactly.
    pub fn reconciles(&self, finalized_debits: u128) -> bool {
        self.net == finalized_debits
    }
}
