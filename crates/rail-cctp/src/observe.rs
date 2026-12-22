use orbitra_rail_common::{
    ChainTransaction, Incident, Metadata, NetworkId, Outcome, ProviderMessage, RailFact, Receipt,
    RouteId,
};

use crate::message::{
    hex_encode_prefixed, message_to_stellar_units, parse_canonical_amount, sha256, CctpError,
    SEPOLIA_DOMAIN, SEPOLIA_NATIVE_ASSET_ID, SEPOLIA_USDC_ASSET_ID,
    STANDARD_MIN_FINALITY_THRESHOLD, STELLAR_NATIVE_ASSET_ID, STELLAR_TESTNET_DOMAIN,
    STELLAR_USDC_ASSET_ID,
};
use crate::prepare::{
    reconcile_fee_components, require_allowance_cleared, require_burn_delta, FeeComponents,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CircleObservationContext {
    pub org_id: String,
    pub treasury_id: String,
    pub intent_id: String,
    pub route: RouteId,
    pub source_tx_id: String,
    pub source_tx_hash: String,
    pub source_height: String,
    pub source_block_hash: String,
    pub source_fee: String,
    pub message_id: String,
    pub receipt_id: String,
    pub incident_id: String,
    pub expected_beneficiary: String,
    pub expected_burned_amount: String,
    pub expected_forwarder: String,
    pub max_fee: String,
    pub observed_at: String,
    /// Source-token balance (before, after) the burn, in that token's own units. `Some` is enforced as exact gross; `None` means unobserved.
    pub burn_balance: Option<(u64, u64)>,
    /// Allowance still granted to the messenger after the burn. `Some(n)` must be 0; `None` means unobserved.
    pub residual_allowance: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttestationReceipt {
    pub status: String,
    pub nonce: [u8; 32],
    pub attestation_hash: [u8; 32],
    pub message_hash: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiveMessageLog {
    pub tx_id: String,
    pub tx_hash: String,
    pub source_domain: u32,
    pub destination_domain: u32,
    pub nonce: [u8; 32],
    pub beneficiary: String,
    pub burned_amount: String,
    pub amount_received: String,
    pub fee_executed: String,
    pub finality_threshold: u32,
    pub forwarder: String,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileFeeResult {
    pub destination_asset: String,
    pub actual: String,
    pub fee: String,
    pub actual_units: i128,
    pub fee_units: i128,
}

#[derive(Debug, Clone)]
pub struct CircleObservationOutcome {
    pub facts: Vec<RailFact>,
    pub reconciled: Option<ReconcileFeeResult>,
}

fn extract_json_str(input: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let pos = input.find(&needle)?;
    let rest = input[pos + needle.len()..]
        .trim_start()
        .strip_prefix(':')?
        .trim_start();
    let rest = rest.strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_string())
}

fn decode_hex_prefixed(s: &str) -> Result<Vec<u8>, String> {
    let hex = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .ok_or("missing 0x")?;
    if hex.is_empty() || hex.len() % 2 != 0 {
        return Err("invalid hex length".to_string());
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

fn parse_hex32(s: &str) -> Result<[u8; 32], String> {
    let bytes = decode_hex_prefixed(s)?;
    if bytes.len() != 32 {
        return Err(format!("expected 32 hex bytes, got {}", bytes.len()));
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    Ok(out)
}

pub fn parse_attestation_fixture_json(input: &str) -> Result<AttestationReceipt, String> {
    let status = extract_json_str(input, "status").ok_or("missing status")?;
    if status != "complete" {
        return Err(format!("attestation not complete: {status}"));
    }
    let att_hex = extract_json_str(input, "attestation").ok_or("missing attestation")?;
    let msg_hex = extract_json_str(input, "message").ok_or("missing message")?;
    let nonce_hex = extract_json_str(input, "eventNonce").ok_or("missing eventNonce")?;
    let nonce = parse_hex32(&nonce_hex)?;
    let att_bytes = decode_hex_prefixed(&att_hex)?;
    let msg_bytes = decode_hex_prefixed(&msg_hex)?;
    Ok(AttestationReceipt {
        status,
        nonce,
        attestation_hash: sha256(&att_bytes),
        message_hash: sha256(&msg_bytes),
    })
}

/// Bind an attestation to the exact message bytes: hash and nonce must both match.
pub fn bind_attestation_to_message(
    att: &AttestationReceipt,
    raw: &[u8],
) -> Result<crate::message::CctpV2Message, crate::message::CctpError> {
    use crate::message::{decode_v2, CctpError};
    if att.status != "complete" {
        return Err(CctpError::InvalidProof("attestation not complete"));
    }
    if sha256(raw) != att.message_hash {
        return Err(CctpError::InvalidProof("attestation message hash mismatch"));
    }
    let msg = decode_v2(raw)?;
    if msg.nonce != att.nonce {
        return Err(CctpError::InvalidProof("attestation nonce mismatch"));
    }
    Ok(msg)
}

pub fn extract_attestation_metadata(att: &AttestationReceipt) -> Metadata {
    Metadata::CircleV2 {
        nonce: att.nonce,
        attestation_hash: att.attestation_hash,
    }
}

pub fn reconcile_fee_and_credit(
    route: RouteId,
    burned_str: &str,
    received_str: &str,
    fee_str: &str,
    max_fee_str: &str,
) -> Result<ReconcileFeeResult, String> {
    let burned = parse_canonical_amount(burned_str).map_err(|e| format!("{e:?}"))?;
    let received = parse_canonical_amount(received_str).map_err(|e| format!("{e:?}"))?;
    let fee = parse_canonical_amount(fee_str).map_err(|e| format!("{e:?}"))?;
    let max_fee = parse_canonical_amount(max_fee_str).map_err(|e| format!("{e:?}"))?;
    if burned <= 0 || received < 0 || fee < 0 || max_fee < 0 {
        return Err("invalid amount".to_string());
    }
    if fee > max_fee {
        return Err(format!("fee {fee} exceeds max_fee {max_fee}"));
    }
    if received.checked_add(fee) != Some(burned) {
        return Err(format!("amount mismatch: {received} + {fee} != {burned}"));
    }
    let (destination_asset, scale) = match route {
        RouteId::CctpStellarSepoliaUsdcV1 => (SEPOLIA_USDC_ASSET_ID.to_string(), 1_i128),
        RouteId::CctpSepoliaStellarUsdcV1 => (STELLAR_USDC_ASSET_ID.to_string(), 10_i128),
        _ => return Err(format!("unsupported route for CircleRail: {route:?}")),
    };
    let actual_units = received.checked_mul(scale).ok_or("actual overflow")?;
    let fee_units = fee.checked_mul(scale).ok_or("fee overflow")?;
    Ok(ReconcileFeeResult {
        destination_asset,
        actual: actual_units.to_string(),
        fee: fee_units.to_string(),
        actual_units,
        fee_units,
    })
}

fn check_observation(
    ctx: &CircleObservationContext,
    att: &AttestationReceipt,
    recv: &ReceiveMessageLog,
    exp_src: u32,
    exp_dst: u32,
) -> (Outcome, Option<&'static str>, Option<ReconcileFeeResult>) {
    if att.status != "complete" && recv.outcome == Outcome::Pending {
        return (Outcome::Pending, None, None);
    }
    if recv.outcome == Outcome::Failed {
        return (Outcome::Failed, Some("CCTP_RECEIVE_FAILED"), None);
    }
    if att.status != "complete" {
        return (Outcome::Failed, Some("CCTP_ATTESTATION_INCOMPLETE"), None);
    }
    if recv.source_domain != exp_src || recv.destination_domain != exp_dst {
        return (Outcome::Failed, Some("CCTP_DOMAIN_MISMATCH"), None);
    }
    if recv.nonce != att.nonce {
        return (Outcome::Failed, Some("CCTP_NONCE_MISMATCH"), None);
    }
    if recv.beneficiary != ctx.expected_beneficiary {
        return (Outcome::Failed, Some("CCTP_BENEFICIARY_MISMATCH"), None);
    }
    if recv.forwarder.is_empty() || !recv.forwarder.eq_ignore_ascii_case(&ctx.expected_forwarder) {
        return (Outcome::Failed, Some("CCTP_FORWARDER_MISMATCH"), None);
    }
    if recv.finality_threshold < STANDARD_MIN_FINALITY_THRESHOLD {
        return (Outcome::Failed, Some("CCTP_FINALITY_TOO_LOW"), None);
    }
    match (
        parse_canonical_amount(&ctx.expected_burned_amount),
        parse_canonical_amount(&recv.burned_amount),
    ) {
        (Ok(a), Ok(b)) if a == b => {}
        _ => return (Outcome::Failed, Some("CCTP_AMOUNT_MISMATCH"), None),
    }
    if let Ok(gross) = parse_canonical_amount(&recv.burned_amount) {
        let gross = u64::try_from(gross).unwrap_or(u64::MAX);
        if let Some((before, after)) = ctx.burn_balance {
            // Balances are in source-token units: Stellar USDC has 7 decimals, the message 6.
            let burned = if exp_src == STELLAR_TESTNET_DOMAIN {
                message_to_stellar_units(gross)
                    .ok()
                    .and_then(|g| u64::try_from(g).ok())
            } else {
                Some(gross)
            };
            if !burned.is_some_and(|g| require_burn_delta(before, after, g).is_ok()) {
                return (Outcome::Failed, Some("CCTP_BURN_DELTA_MISMATCH"), None);
            }
        }
        if let Some(residual) = ctx.residual_allowance {
            if require_allowance_cleared(residual).is_err() {
                return (Outcome::Failed, Some("CCTP_RESIDUAL_ALLOWANCE"), None);
            }
        }
        // Fee components reconciled with checked math against the signed cap and gross.
        let fee = parse_canonical_amount(&recv.fee_executed)
            .ok()
            .and_then(|f| u64::try_from(f).ok());
        let cap = parse_canonical_amount(&ctx.max_fee)
            .ok()
            .and_then(|f| u64::try_from(f).ok());
        match (fee, cap) {
            (Some(provider), Some(cap)) => {
                let comps = FeeComponents {
                    provider,
                    sponsor: 0,
                };
                match reconcile_fee_components(gross, comps, cap) {
                    Err(CctpError::FeeBelowRequired { .. }) => {
                        return (Outcome::Failed, Some("CCTP_FEE_EXCEEDED"), None)
                    }
                    Err(_) => return (Outcome::Failed, Some("CCTP_AMOUNT_MISMATCH"), None),
                    Ok(_) => {}
                }
            }
            _ => return (Outcome::Failed, Some("CCTP_AMOUNT_MISMATCH"), None),
        }
    }
    match reconcile_fee_and_credit(
        ctx.route.clone(),
        &recv.burned_amount,
        &recv.amount_received,
        &recv.fee_executed,
        &ctx.max_fee,
    ) {
        Err(e) if e.contains("exceeds max_fee") => {
            (Outcome::Failed, Some("CCTP_FEE_EXCEEDED"), None)
        }
        Err(_) => (Outcome::Failed, Some("CCTP_AMOUNT_MISMATCH"), None),
        Ok(rec) if recv.outcome == Outcome::Pending => (Outcome::Pending, None, Some(rec)),
        Ok(rec) => (Outcome::Confirmed, None, Some(rec)),
    }
}

pub fn observe_circle(
    ctx: &CircleObservationContext,
    att: &AttestationReceipt,
    recv: &ReceiveMessageLog,
) -> CircleObservationOutcome {
    let (network, fee_asset, exp_src, exp_dst) = match ctx.route {
        RouteId::CctpStellarSepoliaUsdcV1 => (
            NetworkId::StellarTestnet,
            STELLAR_NATIVE_ASSET_ID,
            STELLAR_TESTNET_DOMAIN,
            SEPOLIA_DOMAIN,
        ),
        RouteId::CctpSepoliaStellarUsdcV1 => (
            NetworkId::Eip15511155111,
            SEPOLIA_NATIVE_ASSET_ID,
            SEPOLIA_DOMAIN,
            STELLAR_TESTNET_DOMAIN,
        ),
        _ => {
            return CircleObservationOutcome {
                facts: vec![RailFact::Dispute(Incident {
                    id: ctx.incident_id.clone(),
                    org_id: ctx.org_id.clone(),
                    treasury_id: ctx.treasury_id.clone(),
                    code: "CCTP_UNSUPPORTED_ROUTE".to_string(),
                    evidence_id: recv.tx_hash.clone(),
                    opened_at: ctx.observed_at.clone(),
                    closed: false,
                })],
                reconciled: None,
            };
        }
    };
    let (outcome, dispute_code, reconciled) = check_observation(ctx, att, recv, exp_src, exp_dst);
    let mut facts = vec![
        RailFact::Source(ChainTransaction {
            id: ctx.source_tx_id.clone(),
            org_id: ctx.org_id.clone(),
            network,
            tx_hash: ctx.source_tx_hash.clone(),
            height: ctx.source_height.clone(),
            block_hash: ctx.source_block_hash.clone(),
            result: Outcome::Confirmed,
            fee_asset: fee_asset.to_string(),
            fee: ctx.source_fee.clone(),
            observed_at: ctx.observed_at.clone(),
        }),
        RailFact::Message(
            ProviderMessage {
                id: ctx.message_id.clone(),
                org_id: ctx.org_id.clone(),
                intent_id: ctx.intent_id.clone(),
                route: ctx.route.clone(),
                source_tx_id: ctx.source_tx_id.clone(),
                message_key: hex_encode_prefixed(&att.nonce),
                payload_hash: hex_encode_prefixed(&att.message_hash),
                outcome: outcome.clone(),
            },
            extract_attestation_metadata(att),
        ),
    ];
    if let Some(code) = dispute_code {
        facts.push(RailFact::Dispute(Incident {
            id: ctx.incident_id.clone(),
            org_id: ctx.org_id.clone(),
            treasury_id: ctx.treasury_id.clone(),
            code: code.to_string(),
            evidence_id: recv.tx_hash.clone(),
            opened_at: ctx.observed_at.clone(),
            closed: false,
        }));
    } else if let (Outcome::Confirmed, Some(rec)) = (outcome, &reconciled) {
        facts.push(RailFact::Credit(Receipt {
            id: ctx.receipt_id.clone(),
            org_id: ctx.org_id.clone(),
            intent_id: ctx.intent_id.clone(),
            message_id: ctx.message_id.clone(),
            tx_id: recv.tx_id.clone(),
            asset: rec.destination_asset.clone(),
            actual: rec.actual.clone(),
            fee: rec.fee.clone(),
            beneficiary: recv.beneficiary.clone(),
            observed_at: ctx.observed_at.clone(),
        }));
    }
    CircleObservationOutcome { facts, reconciled }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(route: RouteId) -> CircleObservationContext {
        CircleObservationContext {
            org_id: "org-1".into(),
            treasury_id: "trs-1".into(),
            intent_id: "int-1".into(),
            route,
            source_tx_id: "stx-1".into(),
            source_tx_hash: "0xsrc".into(),
            source_height: "100".into(),
            source_block_hash: "0xblk".into(),
            source_fee: "1000".into(),
            message_id: "msg-1".into(),
            receipt_id: "rcp-1".into(),
            incident_id: "inc-1".into(),
            expected_beneficiary: "dest-acct".into(),
            expected_burned_amount: "10000000".into(),
            expected_forwarder: "0xfwd".into(),
            max_fee: "50000".into(),
            observed_at: "2026-01-01T00:00:00Z".into(),
            burn_balance: None,
            residual_allowance: None,
        }
    }

    fn att(complete: bool) -> AttestationReceipt {
        let json = format!(
            r#"{{"status":"{}","attestation":"0xdeadbeef","message":"0xcafebabe","eventNonce":"0x0000000000000000000000000000000000000000000000000000000000000007"}}"#,
            if complete { "complete" } else { "pending" }
        );
        if complete {
            parse_attestation_fixture_json(&json).expect("valid fixture")
        } else {
            let mut a = att(true);
            a.status = "pending".into();
            a
        }
    }

    fn recv(src: u32, dst: u32, nonce: [u8; 32], outcome: Outcome) -> ReceiveMessageLog {
        ReceiveMessageLog {
            tx_id: "dtx-1".into(),
            tx_hash: "0xdst".into(),
            source_domain: src,
            destination_domain: dst,
            nonce,
            beneficiary: "dest-acct".into(),
            burned_amount: "10000000".into(),
            amount_received: "9950000".into(),
            fee_executed: "50000".into(),
            finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
            forwarder: "0xfwd".into(),
            outcome,
        }
    }

    #[test]
    fn route_27_to_0_and_0_to_27_credit() {
        let a = att(true);
        let r1 = observe_circle(
            &ctx(RouteId::CctpStellarSepoliaUsdcV1),
            &a,
            &recv(
                STELLAR_TESTNET_DOMAIN,
                SEPOLIA_DOMAIN,
                a.nonce,
                Outcome::Confirmed,
            ),
        );
        assert!(matches!(
            &r1.facts[2],
            RailFact::Credit(c) if c.actual == "9950000" && c.fee == "50000" && c.asset == SEPOLIA_USDC_ASSET_ID
        ));
        let r2 = observe_circle(
            &ctx(RouteId::CctpSepoliaStellarUsdcV1),
            &a,
            &recv(
                SEPOLIA_DOMAIN,
                STELLAR_TESTNET_DOMAIN,
                a.nonce,
                Outcome::Confirmed,
            ),
        );
        assert!(matches!(
            &r2.facts[2],
            RailFact::Credit(c) if c.actual == "99500000" && c.fee == "500000" && c.asset == STELLAR_USDC_ASSET_ID
        ));
    }

    #[test]
    fn pending_and_fee_exceeded_and_mismatch() {
        let pending_json = r#"{"status":"pending","attestation":"0xaa","message":"0xbb","eventNonce":"0x0000000000000000000000000000000000000000000000000000000000000007"}"#;
        assert!(parse_attestation_fixture_json(pending_json).is_err());
        let p = att(false);
        let out_p = observe_circle(
            &ctx(RouteId::CctpStellarSepoliaUsdcV1),
            &p,
            &recv(
                STELLAR_TESTNET_DOMAIN,
                SEPOLIA_DOMAIN,
                p.nonce,
                Outcome::Pending,
            ),
        );
        assert_eq!(out_p.facts.len(), 2);
        assert!(
            matches!(&out_p.facts[1], RailFact::Message(m, _) if m.outcome == Outcome::Pending)
        );

        let a = att(true);
        let mut high_fee = recv(
            STELLAR_TESTNET_DOMAIN,
            SEPOLIA_DOMAIN,
            a.nonce,
            Outcome::Confirmed,
        );
        high_fee.fee_executed = "60000".into();
        high_fee.amount_received = "9940000".into();
        let out_fee = observe_circle(&ctx(RouteId::CctpStellarSepoliaUsdcV1), &a, &high_fee);
        assert!(matches!(&out_fee.facts[2], RailFact::Dispute(i) if i.code == "CCTP_FEE_EXCEEDED"));

        let out_dom = observe_circle(
            &ctx(RouteId::CctpStellarSepoliaUsdcV1),
            &a,
            &recv(
                SEPOLIA_DOMAIN,
                STELLAR_TESTNET_DOMAIN,
                a.nonce,
                Outcome::Confirmed,
            ),
        );
        assert!(
            matches!(&out_dom.facts[2], RailFact::Dispute(i) if i.code == "CCTP_DOMAIN_MISMATCH")
        );

        let mut bad_ben = recv(
            STELLAR_TESTNET_DOMAIN,
            SEPOLIA_DOMAIN,
            a.nonce,
            Outcome::Confirmed,
        );
        bad_ben.beneficiary = "attacker".into();
        let out_ben = observe_circle(&ctx(RouteId::CctpStellarSepoliaUsdcV1), &a, &bad_ben);
        assert!(
            matches!(&out_ben.facts[2], RailFact::Dispute(i) if i.code == "CCTP_BENEFICIARY_MISMATCH")
        );
    }
}

/// Pre-registered inbound receiver for one approved plan (SET-01).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboundRegistration {
    pub plan_digest: [u8; 32],
    pub receiver: String,
    pub forwarder: String,
    pub source_domain: u32,
    pub nonce: [u8; 32],
    pub min_net: i128,
    pub max_net: i128,
    pub used: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InboundAttribution {
    Credit {
        index: usize,
        net: i128,
    },
    /// Nonce already consumed: credits zero.
    Replay,
    Quarantine(&'static str),
}

/// Attribute a finalized forwarder mint to exactly one unused registration, from chain events only.
/// `receiver_delta` is the measured token delta on the receiver. Unsolicited, ambiguous or
/// mismatched mints quarantine; nothing is swept.
pub fn attribute_inbound_mint(
    regs: &[InboundRegistration],
    recv: &ReceiveMessageLog,
    hook_plan_digest: [u8; 32],
    receiver_delta: i128,
) -> InboundAttribution {
    if recv.outcome != Outcome::Confirmed {
        return InboundAttribution::Quarantine("INBOUND_NOT_FINAL");
    }
    let hits: Vec<usize> = (0..regs.len())
        .filter(|&i| regs[i].nonce == recv.nonce && regs[i].source_domain == recv.source_domain)
        .collect();
    let i = match hits.as_slice() {
        [] => return InboundAttribution::Quarantine("INBOUND_UNSOLICITED"),
        [i] => *i,
        _ => return InboundAttribution::Quarantine("INBOUND_AMBIGUOUS"),
    };
    let r = &regs[i];
    if r.used {
        return InboundAttribution::Replay;
    }
    if r.forwarder != recv.forwarder
        || r.receiver != recv.beneficiary
        || r.plan_digest != hook_plan_digest
    {
        return InboundAttribution::Quarantine("INBOUND_MISMATCH");
    }
    let minted = match recv.amount_received.parse::<i128>() {
        Ok(v) => v,
        Err(_) => return InboundAttribution::Quarantine("INBOUND_AMOUNT"),
    };
    if minted != receiver_delta || minted < r.min_net || minted > r.max_net {
        return InboundAttribution::Quarantine("INBOUND_AMOUNT");
    }
    InboundAttribution::Credit {
        index: i,
        net: minted,
    }
}

/// Evidence for one proposed USDC corridor (SET-17). Every field is a recorded result, not a default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CorridorEvidence {
    pub official_support: Option<bool>,
    pub deployment_verified: Option<bool>,
    pub asset_verified: Option<bool>,
    pub fees_reconciled: Option<bool>,
    pub fresh_mint_receipt: Option<bool>,
    pub delay_drill: Option<bool>,
    pub beneficiary_recovery_drill: Option<bool>,
}

/// Returns the first missing or failed check; `Ok` only if all seven passed. Missing result fails the gate.
pub fn corridor_gate(e: &CorridorEvidence) -> Result<(), &'static str> {
    let checks = [
        ("CORRIDOR_OFFICIAL_SUPPORT", e.official_support),
        ("CORRIDOR_DEPLOYMENT", e.deployment_verified),
        ("CORRIDOR_ASSET", e.asset_verified),
        ("CORRIDOR_FEES", e.fees_reconciled),
        ("CORRIDOR_FRESH_MINT", e.fresh_mint_receipt),
        ("CORRIDOR_DELAY_DRILL", e.delay_drill),
        ("CORRIDOR_RECOVERY_DRILL", e.beneficiary_recovery_drill),
    ];
    for (code, v) in checks {
        if v != Some(true) {
            return Err(code);
        }
    }
    Ok(())
}
