//! Public settlement receipt, version 1 (spec/fixtures/public-settlement/CONTRACT.md).
//! Mirrors packages/sdk `settlement.ts`; shared cases live in
//! spec/fixtures/public-settlement/parity.
//!
//! `parse_settlement` reads an API response. `verify_settlement` checks that the supplied evidence
//! agrees with itself and with the caller's own expected values. Neither fetches live chain data.

use crate::json::{self, Value};
use crate::OrbitraError;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlementAttempt {
    pub attempt: i64,
    pub outcome: String,
    pub tx_hash: String,
    pub log_index: Option<i64>,
}

/// The fields verification reads. Amounts are base units; unknown is `None`, never zero.
/// Enumerated strings are validated by `parse_settlement`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Settlement {
    pub completeness: String,
    pub source_tx_hash: Option<String>,
    pub source_status: String,
    pub source_amount: Option<u128>,
    pub delivery: String,
    pub application: String,
    pub attempts: Vec<SettlementAttempt>,
    pub holder: String,
    pub claim_state: Option<i64>,
    pub holder_address: Option<String>,
    pub holder_amount: Option<u128>,
    pub gross: Option<u128>,
    pub fee: Option<u128>,
    pub net: Option<u128>,
    pub deposited: Option<u128>,
    pub reclaimed: Option<u128>,
    pub digest: Option<String>,
    pub vault: Option<String>,
    pub target: Option<String>,
    pub beneficiary: Option<String>,
    pub next_action: String,
}

/// Values the caller already trusts, for example from its own approval record.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SettlementExpected {
    pub source_tx_hash: Option<String>,
    pub digest: Option<String>,
    pub vault: Option<String>,
    pub target: Option<String>,
    pub beneficiary: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlementReport {
    /// `DEPOSITED`, `RECLAIMED`, `HELD_IN_VAULT`, `BURN_FAILED` or `UNVERIFIED`.
    pub outcome: &'static str,
    /// Empty exactly when `outcome` is not `UNVERIFIED`.
    pub reasons: Vec<String>,
    pub net: Option<u128>,
    pub deposited: Option<u128>,
    pub reclaimed: Option<u128>,
    pub next_action: String,
}

type Obj = BTreeMap<String, Value>;

fn bad(what: &str) -> OrbitraError {
    OrbitraError::invalid_request(format!("Settlement receipt: invalid {what}."))
}

fn obj(v: Option<Value>, what: &str) -> Result<Obj, OrbitraError> {
    match v {
        None | Some(Value::Null) => Ok(Obj::new()),
        Some(Value::Object(o)) => Ok(o),
        _ => Err(bad(what)),
    }
}

fn text(o: &mut Obj, key: &str) -> Result<Option<String>, OrbitraError> {
    match o.remove(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Str(s)) => Ok(Some(s)),
        _ => Err(bad(key)),
    }
}

fn units(o: &mut Obj, key: &str) -> Result<Option<u128>, OrbitraError> {
    let Some(s) = text(o, key)? else {
        return Ok(None);
    };
    let canonical =
        s.len() <= 38 && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0'));
    match s.parse() {
        Ok(n) if canonical => Ok(Some(n)),
        _ => Err(bad(key)),
    }
}

fn int(o: &mut Obj, key: &str) -> Result<Option<i64>, OrbitraError> {
    match o.remove(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Int(n)) if n >= 0 => Ok(Some(n)),
        _ => Err(bad(key)),
    }
}

fn pick(o: &mut Obj, key: &str, default: &str, all: &[&str]) -> Result<String, OrbitraError> {
    let v = text(o, key)?.unwrap_or_else(|| default.to_owned());
    if all.contains(&v.as_str()) {
        Ok(v)
    } else {
        Err(bad(key))
    }
}

/// Parse only: errors on a malformed response. Unknown extra fields are ignored.
pub fn parse_settlement(raw: &str) -> Result<Settlement, OrbitraError> {
    from_value(json::parse(raw)?)
}

fn from_value(value: Value) -> Result<Settlement, OrbitraError> {
    let mut r = obj(Some(value), "receipt")?;
    if r.remove("version") != Some(Value::Int(1)) {
        return Err(bad("version"));
    }
    let mut evidence = obj(r.remove("evidence"), "evidence")?;
    let mut source = obj(r.remove("source"), "source")?;
    let mut delivery = obj(r.remove("delivery"), "delivery")?;
    let mut application = obj(r.remove("application"), "application")?;
    let mut disposition = obj(r.remove("disposition"), "disposition")?;
    let mut amounts = obj(r.remove("amounts"), "amounts")?;
    let mut binding = obj(r.remove("binding"), "binding")?;
    let raw_attempts = match application.remove("attempts") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a,
        _ => return Err(bad("attempts")),
    };
    let mut attempts = Vec::with_capacity(raw_attempts.len());
    for value in raw_attempts {
        let mut a = obj(Some(value), "attempt")?;
        attempts.push(SettlementAttempt {
            attempt: int(&mut a, "attempt")?.ok_or_else(|| bad("attempt"))?,
            outcome: pick(&mut a, "outcome", "", &["DEPOSITED", "REJECTED"])?,
            tx_hash: text(&mut a, "txHash")?.ok_or_else(|| bad("txHash"))?,
            log_index: int(&mut a, "logIndex")?,
        });
    }
    Ok(Settlement {
        completeness: pick(
            &mut evidence,
            "completeness",
            "",
            &[
                "COMPLETE",
                "PENDING",
                "UNAVAILABLE",
                "AMBIGUOUS",
                "CONTRADICTORY",
                "UNSUPPORTED",
            ],
        )?,
        source_tx_hash: text(&mut source, "txHash")?,
        source_status: pick(
            &mut source,
            "status",
            "UNKNOWN",
            &["BURNED", "FAILED", "UNKNOWN"],
        )?,
        source_amount: units(&mut source, "amount")?,
        delivery: pick(
            &mut delivery,
            "state",
            "UNKNOWN",
            &["PENDING", "ATTESTED", "FUNDED", "UNKNOWN"],
        )?,
        application: pick(
            &mut application,
            "result",
            "UNKNOWN",
            &["NOT_ATTEMPTED", "DEPOSITED", "REJECTED", "UNKNOWN"],
        )?,
        attempts,
        holder: pick(
            &mut disposition,
            "holder",
            "UNKNOWN",
            &[
                "IN_TRANSIT",
                "VAULT",
                "APPLICATION",
                "BENEFICIARY",
                "UNKNOWN",
            ],
        )?,
        claim_state: int(&mut disposition, "claimState")?,
        holder_address: text(&mut disposition, "address")?,
        holder_amount: units(&mut disposition, "amount")?,
        gross: units(&mut amounts, "gross")?,
        fee: units(&mut amounts, "fee")?,
        net: units(&mut amounts, "net")?,
        deposited: units(&mut amounts, "deposited")?,
        reclaimed: units(&mut amounts, "reclaimed")?,
        digest: text(&mut binding, "digest")?,
        vault: text(&mut binding, "vault")?,
        target: text(&mut binding, "target")?,
        beneficiary: text(&mut binding, "beneficiary")?,
        next_action: pick(
            &mut r,
            "nextAction",
            "",
            &[
                "NONE",
                "WAIT",
                "BENEFICIARY_MAY_RETRY_OR_RECLAIM",
                "DO_NOT_PAY_AGAIN_REVIEW",
                "REVIEW_EVIDENCE",
            ],
        )?,
    })
}

fn differs(got: &Option<String>, want: &Option<String>) -> bool {
    matches!((got, want), (Some(g), Some(w)) if !g.eq_ignore_ascii_case(w))
}

#[derive(Default)]
struct Reasons(Vec<String>);

impl Reasons {
    fn check(&mut self, failed: bool, code: &str) {
        if failed && !self.0.iter().any(|c| c == code) {
            self.0.push(code.to_owned());
        }
    }
}

/// Local consistency check of supplied evidence. It does not read any chain.
pub fn verify_settlement(s: &Settlement, expected: &SettlementExpected) -> SettlementReport {
    let mut reasons = Reasons::default();
    reasons.check(
        differs(&s.source_tx_hash, &expected.source_tx_hash),
        "SOURCE_HASH_MISMATCH",
    );
    reasons.check(differs(&s.digest, &expected.digest), "DIGEST_MISMATCH");
    reasons.check(differs(&s.vault, &expected.vault), "VAULT_MISMATCH");
    reasons.check(differs(&s.target, &expected.target), "TARGET_MISMATCH");
    reasons.check(
        differs(&s.beneficiary, &expected.beneficiary),
        "BENEFICIARY_MISMATCH",
    );

    let mut outcome = "UNVERIFIED";
    let retry = "BENEFICIARY_MAY_RETRY_OR_RECLAIM";
    if s.completeness != "COMPLETE" {
        reasons.check(true, &s.completeness);
        reasons.check(s.next_action == retry, "UNSAFE_ADVICE");
    } else if s.source_status == "FAILED" {
        reasons.check(
            s.delivery == "ATTESTED" || s.delivery == "FUNDED" || !s.attempts.is_empty(),
            "CONFLICTING",
        );
        reasons.check(s.next_action != "NONE", "UNSAFE_ADVICE");
        outcome = "BURN_FAILED";
    } else {
        let bound = [
            &s.source_tx_hash,
            &s.digest,
            &s.vault,
            &s.target,
            &s.beneficiary,
        ]
        .iter()
        .all(|v| v.is_some());
        let amounts = (
            s.source_amount,
            s.gross,
            s.fee,
            s.net,
            s.deposited,
            s.reclaimed,
            s.holder_amount,
        );
        match amounts {
            (
                Some(sent),
                Some(gross),
                Some(fee),
                Some(net),
                Some(deposited),
                Some(reclaimed),
                Some(held),
            ) if bound
                && s.source_status == "BURNED"
                && s.delivery == "FUNDED"
                && s.holder != "UNKNOWN"
                && s.application != "UNKNOWN" =>
            {
                // Stellar USDC has 7 decimals, the destination 6.
                reasons.check(
                    gross.checked_mul(10) != Some(sent)
                        || fee.checked_add(net) != Some(gross)
                        || held != net
                        || deposited.checked_add(reclaimed).is_none_or(|t| t > net),
                    "AMOUNT_MISMATCH",
                );

                let seen: BTreeSet<_> = s
                    .attempts
                    .iter()
                    .map(|a| (a.tx_hash.to_ascii_lowercase(), a.log_index))
                    .collect();
                reasons.check(
                    s.attempts.windows(2).any(|w| w[1].attempt <= w[0].attempt)
                        || seen.len() != s.attempts.len(),
                    "DUPLICATE_ATTEMPT",
                );

                let done = s.application == "DEPOSITED";
                let back = reclaimed > 0;
                let last = s.attempts.last().map(|a| a.outcome.as_str());
                let credited = |a: &SettlementAttempt| a.outcome == "DEPOSITED";
                let before_last = &s.attempts[..s.attempts.len().saturating_sub(1)];
                let holder = s.holder.as_str();
                reasons.check(
                    deposited != if done { net } else { 0 }
                        || (back && (reclaimed != net || done || holder != "BENEFICIARY"))
                        || (done && last != Some("DEPOSITED"))
                        || (!done && s.attempts.iter().any(credited))
                        || before_last.iter().any(credited)
                        || (s.application == "REJECTED" && last != Some("REJECTED"))
                        || holder == "IN_TRANSIT"
                        || (holder == "APPLICATION" && !done)
                        || (holder == "BENEFICIARY" && !done && !back)
                        || (holder == "VAULT" && (done || back))
                        || s.claim_state
                            .is_some_and(|c| (c == 3) != done || (c == 4) != back),
                    "CONFLICTING",
                );

                reasons.check(
                    holder == "BENEFICIARY" && differs(&s.holder_address, &s.beneficiary),
                    "BENEFICIARY_MISMATCH",
                );
                reasons.check(
                    holder == "VAULT" && differs(&s.holder_address, &s.vault),
                    "VAULT_MISMATCH",
                );
                reasons.check(
                    holder == "APPLICATION" && differs(&s.holder_address, &s.target),
                    "TARGET_MISMATCH",
                );

                let allowed: &[&str] = if done {
                    outcome = "DEPOSITED";
                    &["NONE"]
                } else if back {
                    outcome = "RECLAIMED";
                    &["DO_NOT_PAY_AGAIN_REVIEW"]
                } else {
                    outcome = "HELD_IN_VAULT";
                    &["WAIT", retry]
                };
                reasons.check(!allowed.contains(&s.next_action.as_str()), "UNSAFE_ADVICE");
            }
            _ => reasons.check(true, "MISSING_EVIDENCE"),
        }
    }

    let reasons = reasons.0;
    let ok = reasons.is_empty();
    let shown = ok && outcome != "BURN_FAILED";
    let next_action = if ok {
        s.next_action.clone()
    } else if reasons == ["PENDING"] {
        "WAIT".to_owned()
    } else {
        "REVIEW_EVIDENCE".to_owned()
    };
    SettlementReport {
        outcome: if ok { outcome } else { "UNVERIFIED" },
        reasons,
        net: s.net.filter(|_| shown),
        deposited: s.deposited.filter(|_| shown),
        reclaimed: s.reclaimed.filter(|_| shown),
        next_action,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../spec/fixtures/public-settlement"
    );

    fn load(path: &str) -> Value {
        let raw = std::fs::read_to_string(format!("{DIR}/{path}")).expect(path);
        json::parse(&raw).expect(path)
    }

    fn map(v: Value) -> Obj {
        obj(Some(v), "fixture").expect("object")
    }

    fn set(value: &mut Value, path: &str, new: Value) {
        let Value::Object(o) = value else {
            panic!("not an object at {path}")
        };
        match path.split_once('.') {
            Some((head, rest)) => set(o.get_mut(head).expect(head), rest, new),
            None => {
                o.insert(path.to_owned(), new);
            }
        }
    }

    fn string(v: Option<Value>) -> Option<String> {
        match v {
            Some(Value::Str(s)) => Some(s),
            _ => None,
        }
    }

    #[test]
    fn shared_parity_cases() {
        let Some(Value::Array(cases)) = map(load("parity/cases.json")).remove("cases") else {
            panic!("cases");
        };
        assert!(cases.len() >= 18);
        for case in cases {
            let mut c = map(case);
            let name = string(c.remove("name")).expect("name");
            let base = string(c.remove("base"));
            let mut receipt = load(base.as_deref().unwrap_or("recovered-rejection.json"));
            for (path, v) in map(c.remove("set").expect("set")) {
                set(&mut receipt, &path, v);
            }
            let mut e = map(c.remove("expected").expect("expected"));
            let expected = SettlementExpected {
                source_tx_hash: string(e.remove("sourceTxHash")),
                digest: string(e.remove("digest")),
                vault: string(e.remove("vault")),
                target: string(e.remove("target")),
                beneficiary: string(e.remove("beneficiary")),
            };
            let report = verify_settlement(&from_value(receipt).expect(&name), &expected);

            let mut want = map(c.remove("want").expect("want"));
            let Some(Value::Array(reasons)) = want.remove("reasons") else {
                panic!("reasons");
            };
            let reasons: Vec<String> = reasons
                .into_iter()
                .filter_map(|v| string(Some(v)))
                .collect();
            let amount = |v: Option<Value>| string(v).map(|s| s.parse::<u128>().expect("amount"));
            assert_eq!(report.reasons, reasons, "{name}");
            assert_eq!(
                Some(report.outcome.to_owned()),
                string(want.remove("outcome")),
                "{name}"
            );
            assert_eq!(report.net, amount(want.remove("net")), "{name}");
            assert_eq!(report.deposited, amount(want.remove("deposited")), "{name}");
            assert_eq!(report.reclaimed, amount(want.remove("reclaimed")), "{name}");
            assert_eq!(
                Some(report.next_action),
                string(want.remove("nextAction")),
                "{name}"
            );
        }
    }

    #[test]
    fn every_recorded_fixture_is_consistent() {
        for entry in std::fs::read_dir(DIR).expect("fixtures") {
            let path = entry.expect("entry").path();
            if path.extension().is_some_and(|e| e == "json") {
                let raw = std::fs::read_to_string(&path).expect("read");
                let s = parse_settlement(&raw).expect("parse");
                let report = verify_settlement(&s, &SettlementExpected::default());
                assert!(report.reasons.is_empty(), "{path:?}: {:?}", report.reasons);
            }
        }
    }

    #[test]
    fn malformed_responses_are_rejected() {
        for (path, v) in [
            ("version", Value::Int(2)),
            ("amounts.net", Value::Str("1.5".into())),
            ("amounts.net", Value::Str("01".into())),
            ("disposition.holder", Value::Str("NOBODY".into())),
            ("nextAction", Value::Null),
        ] {
            let mut receipt = load("recovered-rejection.json");
            set(&mut receipt, path, v);
            assert!(from_value(receipt).is_err(), "{path}");
        }
    }
}
