use std::fmt;

use crate::packet::{
    hex_encode_prefixed, parse_canonical_amount, parse_evm_address, parse_guid, parse_hex32,
    sd_to_ld, sha256, verify_packet_peers, LayerZeroError, ValidatedOftWiring,
    ORBLZ_DESTINATION_ASSET_ID, SEPOLIA_EID, STELLAR_NATIVE_ASSET_ID, STELLAR_TESTNET_EID,
};
use orbitra_rail_common::{
    Amount, ChainTransaction, Incident, Metadata, NetworkId, Outcome, ProviderMessage, RailFact,
    Receipt, RouteId, Time,
};

#[derive(Debug)]
pub enum LzObserveError {
    Packet(LayerZeroError),
    MalformedFixture(&'static str),
    InvalidStatus(String),
    MissingField(&'static str),
}

impl From<LayerZeroError> for LzObserveError {
    fn from(err: LayerZeroError) -> Self {
        Self::Packet(err)
    }
}

impl fmt::Display for LzObserveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Packet(err) => write!(f, "packet error: {err}"),
            Self::MalformedFixture(msg) => write!(f, "malformed fixture: {msg}"),
            Self::InvalidStatus(status) => write!(f, "invalid lz scan status: {status}"),
            Self::MissingField(field) => write!(f, "missing fixture field: {field}"),
        }
    }
}

impl std::error::Error for LzObserveError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LzDeliveryStatus {
    Inflight,
    Confirming,
    Delivered,
    Failed,
    Blocked,
}

impl LzDeliveryStatus {
    fn parse(raw: &str) -> Result<Self, LzObserveError> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "INFLIGHT" => Ok(Self::Inflight),
            "CONFIRMING" => Ok(Self::Confirming),
            "DELIVERED" => Ok(Self::Delivered),
            "FAILED" => Ok(Self::Failed),
            "BLOCKED" => Ok(Self::Blocked),
            _ => Err(LzObserveError::InvalidStatus(raw.to_owned())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LzObservationContext {
    pub org_id: String,
    pub treasury_id: String,
    pub intent_id: String,
    pub observed_at: Time,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LzSourceSendEvent {
    pub guid: String,
    pub src_eid: u32,
    pub dst_eid: u32,
    pub tx_hash: String,
    pub height: Amount,
    pub block_hash: String,
    pub payload_hash: String,
    pub recipient: String,
    pub amount_sd: u64,
    pub fee: Amount,
    pub observed_at: Time,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LzDestinationReceiveEvent {
    pub guid: String,
    pub src_eid: u32,
    pub dst_eid: u32,
    pub network: NetworkId,
    pub tx_hash: String,
    pub payload_hash: String,
    pub recipient: String,
    pub amount_received_ld: Amount,
    pub fee: Amount,
    pub observed_at: Time,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LzScanFixture {
    pub guid: String,
    pub src_eid: u32,
    pub dst_eid: u32,
    pub status: LzDeliveryStatus,
    pub src_tx_hash: Option<String>,
    pub dst_tx_hash: Option<String>,
    pub payload_hash: Option<String>,
}

#[derive(Debug, Clone)]
pub struct OftObservationResult {
    pub guid: [u8; 32],
    pub status: LzDeliveryStatus,
    pub disputed: bool,
    pub dispute_code: Option<&'static str>,
    pub facts: Vec<RailFact>,
}

fn find_top_json_field<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut depth = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                let str_start = i + 1;
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                    } else if bytes[i] == b'"' {
                        break;
                    } else {
                        i += 1;
                    }
                }
                let str_end = i;
                if i < bytes.len() {
                    i += 1;
                }
                if depth == 1 && &src[str_start..str_end] == key {
                    let after = src[i..].trim_start();
                    if let Some(val) = after.strip_prefix(':') {
                        return Some(val.trim_start());
                    }
                }
            }
            b'{' | b'[' => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
    None
}

fn extract_top_json_str(src: &str, key: &str) -> Option<String> {
    let (mut out, mut esc) = (String::new(), false);
    for ch in find_top_json_field(src, key)?.strip_prefix('"')?.chars() {
        if esc {
            out.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn extract_top_json_obj<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let val = find_top_json_field(src, key)?;
    if !val.starts_with('{') {
        return None;
    }
    let (mut depth, mut in_str, mut esc) = (0usize, false, false);
    for (idx, ch) in val.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&val[..=idx]);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_json_field<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let mut rest = src;
    while let Some(pos) = rest.find(&needle) {
        let after = rest[pos + needle.len()..].trim_start();
        if let Some(val) = after.strip_prefix(':') {
            return Some(val.trim_start());
        }
        rest = &rest[pos + needle.len()..];
    }
    None
}

fn extract_json_str(src: &str, key: &str) -> Option<String> {
    let (mut out, mut esc) = (String::new(), false);
    for ch in find_json_field(src, key)?.strip_prefix('"')?.chars() {
        if esc {
            out.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn extract_json_u32(src: &str, key: &str) -> Option<u32> {
    let val = find_json_field(src, key)?;
    let n = val.bytes().take_while(u8::is_ascii_digit).count();
    (n > 0).then(|| val[..n].parse().ok()).flatten()
}

fn extract_first_array_obj<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let val = find_json_field(src, key)?;
    let arr_body = val.strip_prefix('[')?.trim_start();
    if !arr_body.starts_with('{') {
        return None;
    }
    let (mut depth, mut in_str, mut esc) = (0usize, false, false);
    for (idx, ch) in arr_body.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&arr_body[..=idx]);
                }
            }
            _ => {}
        }
    }
    None
}

pub fn parse_lz_scan_fixture_json(input: &str) -> Result<LzScanFixture, LzObserveError> {
    let trimmed = input.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return Err(LzObserveError::MalformedFixture("expected JSON object"));
    }
    let entry = extract_first_array_obj(trimmed, "data").unwrap_or(trimmed);
    let guid = extract_top_json_str(entry, "guid")
        .or_else(|| extract_json_str(entry, "guid"))
        .ok_or(LzObserveError::MissingField("guid"))?;
    parse_hex32(&guid)?;
    let pathway = extract_top_json_obj(entry, "pathway");
    let src_eid = pathway
        .and_then(|p| extract_json_u32(p, "srcEid"))
        .or_else(|| extract_json_u32(entry, "srcEid"))
        .ok_or(LzObserveError::MissingField("srcEid"))?;
    let dst_eid = pathway
        .and_then(|p| extract_json_u32(p, "dstEid"))
        .or_else(|| extract_json_u32(entry, "dstEid"))
        .ok_or(LzObserveError::MissingField("dstEid"))?;
    let status_raw = extract_top_json_obj(entry, "status")
        .and_then(|o| extract_json_str(o, "name"))
        .or_else(|| extract_top_json_str(entry, "status"))
        .ok_or(LzObserveError::MissingField("status"))?;
    let status = LzDeliveryStatus::parse(&status_raw)?;
    let src_tx_hash = extract_top_json_str(entry, "srcTxHash").or_else(|| {
        extract_top_json_obj(entry, "source").and_then(|o| extract_json_str(o, "txHash"))
    });
    let dst_tx_hash = extract_top_json_str(entry, "dstTxHash").or_else(|| {
        extract_top_json_obj(entry, "destination").and_then(|o| extract_json_str(o, "txHash"))
    });
    let payload_hash = extract_json_str(entry, "payloadHash");
    Ok(LzScanFixture {
        guid,
        src_eid,
        dst_eid,
        status,
        src_tx_hash,
        dst_tx_hash,
        payload_hash,
    })
}

pub fn verify_oft_guid_binding(
    send: &LzSourceSendEvent,
    scan: &LzScanFixture,
    recv: Option<&LzDestinationReceiveEvent>,
) -> Result<[u8; 32], &'static str> {
    let send_guid = parse_hex32(&send.guid).map_err(|_| "LZ_INVALID_GUID")?;
    if parse_hex32(&scan.guid).map_err(|_| "LZ_INVALID_GUID")? != send_guid {
        return Err("LZ_GUID_MISMATCH");
    }
    if send.src_eid != STELLAR_TESTNET_EID
        || scan.src_eid != STELLAR_TESTNET_EID
        || send.dst_eid != SEPOLIA_EID
        || scan.dst_eid != SEPOLIA_EID
    {
        return Err("LZ_EID_MISMATCH");
    }
    let send_ph = parse_hex32(&send.payload_hash).map_err(|_| "LZ_INVALID_PAYLOAD_HASH")?;
    if let Some(ph) = &scan.payload_hash {
        if parse_hex32(ph).map_err(|_| "LZ_INVALID_PAYLOAD_HASH")? != send_ph {
            return Err("LZ_PAYLOAD_HASH_MISMATCH");
        }
    }
    if sd_to_ld(send.amount_sd).is_err() {
        return Err("LZ_AMOUNT_MISMATCH");
    }
    if let Some(r) = recv {
        if parse_hex32(&r.guid).map_err(|_| "LZ_INVALID_GUID")? != send_guid {
            return Err("LZ_GUID_MISMATCH");
        }
        if r.src_eid != STELLAR_TESTNET_EID
            || r.dst_eid != SEPOLIA_EID
            || r.network != NetworkId::Eip15511155111
        {
            return Err("LZ_EID_MISMATCH");
        }
        if parse_hex32(&r.payload_hash).map_err(|_| "LZ_INVALID_PAYLOAD_HASH")? != send_ph {
            return Err("LZ_PAYLOAD_HASH_MISMATCH");
        }
        if parse_evm_address(&send.recipient).map_err(|_| "LZ_INVALID_RECIPIENT")?
            != parse_evm_address(&r.recipient).map_err(|_| "LZ_INVALID_RECIPIENT")?
        {
            return Err("LZ_RECIPIENT_MISMATCH");
        }
        let received =
            parse_canonical_amount(&r.amount_received_ld).map_err(|_| "LZ_AMOUNT_MISMATCH")?;
        if received != i128::from(send.amount_sd) {
            return Err("LZ_AMOUNT_MISMATCH");
        }
    }
    Ok(send_guid)
}

/// Destination-side proof that the credit is the directed ORBLZ OFT transfer Orbitra sent.
pub struct LzFinalEvidence<'a> {
    /// Raw delivered OFT packet (header, GUID, OFT message) as observed on the destination.
    pub packet: &'a [u8],
    pub wiring: &'a ValidatedOftWiring,
    /// Destination token identity read from the receive log, not from the request.
    pub asset: &'a str,
    pub balance_before: &'a Amount,
    pub balance_after: &'a Amount,
}

/// Fail-closed final-credit check: GUID, peers, amount, asset and the beneficiary's token delta.
pub fn verify_oft_final_credit(
    send: &LzSourceSendEvent,
    scan: &LzScanFixture,
    recv: &LzDestinationReceiveEvent,
    ev: &LzFinalEvidence<'_>,
) -> Result<[u8; 32], &'static str> {
    let guid = verify_oft_guid_binding(send, scan, Some(recv))?;
    let proof = parse_guid(ev.packet).map_err(|e| match e {
        LayerZeroError::NonEmptyComposeMsg(_) => "LZ_COMPOSE_UNSUPPORTED",
        LayerZeroError::EidSwap { .. } => "LZ_REVERSE_DIRECTION",
        LayerZeroError::InvalidGuid { .. } => "LZ_GUID_MISMATCH",
        _ => "LZ_INVALID_PACKET",
    })?;
    verify_packet_peers(&proof, ev.wiring).map_err(|_| "LZ_PEER_MISMATCH")?;
    if proof.guid != guid {
        return Err("LZ_GUID_MISMATCH");
    }
    if ev.asset != ORBLZ_DESTINATION_ASSET_ID {
        return Err("LZ_ASSET_UNSUPPORTED");
    }
    if proof.amount_sd != send.amount_sd
        || proof.beneficiary
            != parse_evm_address(&recv.recipient).map_err(|_| "LZ_INVALID_RECIPIENT")?
    {
        return Err("LZ_AMOUNT_MISMATCH");
    }
    let before = parse_canonical_amount(ev.balance_before).map_err(|_| "LZ_DELTA_MISMATCH")?;
    let after = parse_canonical_amount(ev.balance_after).map_err(|_| "LZ_DELTA_MISMATCH")?;
    match after.checked_sub(before) {
        Some(delta) if delta == i128::from(proof.amount_sd) => Ok(guid),
        _ => Err("LZ_DELTA_MISMATCH"),
    }
}

/// Like `observe_oft`, but a delivered credit needs final evidence; without it the credit is a dispute.
pub fn observe_oft_strict(
    ctx: &LzObservationContext,
    send: &LzSourceSendEvent,
    scan: &LzScanFixture,
    recv_opt: Option<&LzDestinationReceiveEvent>,
    evidence: Option<&LzFinalEvidence<'_>>,
) -> Result<OftObservationResult, LzObserveError> {
    let extra = match (scan.status, recv_opt) {
        (LzDeliveryStatus::Delivered, Some(recv)) => match evidence {
            None => Some("LZ_MISSING_FINAL_EVIDENCE"),
            Some(ev) => verify_oft_final_credit(send, scan, recv, ev).err(),
        },
        _ => None,
    };
    observe_oft_inner(ctx, send, scan, recv_opt, extra)
}

/// Unbound legacy observer: trusts the caller's receive event. Test-only; production uses `observe_oft_strict`.
#[cfg(test)]
pub fn observe_oft(
    ctx: &LzObservationContext,
    send: &LzSourceSendEvent,
    scan: &LzScanFixture,
    recv_opt: Option<&LzDestinationReceiveEvent>,
) -> Result<OftObservationResult, LzObserveError> {
    observe_oft_inner(ctx, send, scan, recv_opt, None)
}

fn observe_oft_inner(
    ctx: &LzObservationContext,
    send: &LzSourceSendEvent,
    scan: &LzScanFixture,
    recv_opt: Option<&LzDestinationReceiveEvent>,
    extra_dispute: Option<&'static str>,
) -> Result<OftObservationResult, LzObserveError> {
    let guid = parse_hex32(&send.guid)?;
    let _ = parse_canonical_amount(&send.height)?;
    let _ = parse_canonical_amount(&send.fee)?;
    let payload_hex = hex_encode_prefixed(&parse_hex32(&send.payload_hash)?);
    let guid_hex = hex_encode_prefixed(&guid);
    let source_tx_id = format!("lz-src-{}", send.tx_hash);
    let message_id = format!("lz-msg-{guid_hex}");
    let dispute_code = match verify_oft_guid_binding(send, scan, recv_opt) {
        Err(code) => Some(code),
        Ok(_) => match scan.status {
            LzDeliveryStatus::Inflight | LzDeliveryStatus::Confirming => None,
            LzDeliveryStatus::Delivered if recv_opt.is_some() => None,
            LzDeliveryStatus::Delivered => Some("LZ_MISSING_DESTINATION_RECEIPT"),
            LzDeliveryStatus::Failed => Some("LZ_DELIVERY_FAILED"),
            LzDeliveryStatus::Blocked => Some("LZ_DELIVERY_BLOCKED"),
        },
    }
    .or(extra_dispute);
    let outcome = if dispute_code.is_some() {
        Outcome::Failed
    } else if scan.status == LzDeliveryStatus::Delivered {
        Outcome::Confirmed
    } else {
        Outcome::Pending
    };
    let mut facts = vec![
        RailFact::Source(ChainTransaction {
            id: source_tx_id.clone(),
            org_id: ctx.org_id.clone(),
            network: NetworkId::StellarTestnet,
            tx_hash: send.tx_hash.clone(),
            height: send.height.clone(),
            block_hash: send.block_hash.clone(),
            result: Outcome::Confirmed,
            fee_asset: STELLAR_NATIVE_ASSET_ID.to_owned(),
            fee: send.fee.clone(),
            observed_at: send.observed_at.clone(),
        }),
        RailFact::Message(
            ProviderMessage {
                id: message_id.clone(),
                org_id: ctx.org_id.clone(),
                intent_id: ctx.intent_id.clone(),
                route: RouteId::OftStellarSepoliaOrblzV1,
                source_tx_id,
                message_key: guid_hex.clone(),
                payload_hash: payload_hex,
                outcome,
            },
            Metadata::OftV2 {
                guid,
                src_eid: send.src_eid,
                dst_eid: send.dst_eid,
            },
        ),
    ];
    match (dispute_code, scan.status, recv_opt) {
        (Some(code), _, _) => {
            let evidence = sha256(format!("{code}:{guid_hex}:{}", send.tx_hash).as_bytes());
            facts.push(RailFact::Dispute(Incident {
                id: format!("lz-inc-{guid_hex}"),
                org_id: ctx.org_id.clone(),
                treasury_id: ctx.treasury_id.clone(),
                code: code.to_owned(),
                evidence_id: hex_encode_prefixed(&evidence),
                opened_at: ctx.observed_at.clone(),
                closed: false,
            }));
        }
        (None, LzDeliveryStatus::Delivered, Some(recv)) => {
            let _ = parse_canonical_amount(&recv.fee)?;
            let beneficiary = hex_encode_prefixed(&parse_evm_address(&recv.recipient)?);
            facts.push(RailFact::Credit(Receipt {
                id: format!("lz-rcpt-{guid_hex}"),
                org_id: ctx.org_id.clone(),
                intent_id: ctx.intent_id.clone(),
                message_id,
                tx_id: recv.tx_hash.clone(),
                asset: ORBLZ_DESTINATION_ASSET_ID.to_owned(),
                actual: recv.amount_received_ld.clone(),
                fee: recv.fee.clone(),
                beneficiary,
                observed_at: recv.observed_at.clone(),
            }));
        }
        _ => {}
    }
    Ok(OftObservationResult {
        guid,
        status: scan.status,
        disputed: dispute_code.is_some(),
        dispute_code,
        facts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUID: &str = "0x1111111111111111111111111111111111111111111111111111111111111111";
    const PHASH: &str = "0x2222222222222222222222222222222222222222222222222222222222222222";
    const TO: &str = "0xabcdef0123456789abcdef0123456789abcdef01";

    fn ctx() -> LzObservationContext {
        LzObservationContext {
            org_id: "org-1".into(),
            treasury_id: "tr-1".into(),
            intent_id: "int-1".into(),
            observed_at: "2026-12-17T00:00:10Z".into(),
        }
    }

    fn send() -> LzSourceSendEvent {
        LzSourceSendEvent {
            guid: GUID.into(),
            src_eid: STELLAR_TESTNET_EID,
            dst_eid: SEPOLIA_EID,
            tx_hash: "0xsrc".into(),
            height: "42".into(),
            block_hash: "0xblk".into(),
            payload_hash: PHASH.into(),
            recipient: TO.into(),
            amount_sd: 500_000,
            fee: "100".into(),
            observed_at: "2026-12-17T00:00:00Z".into(),
        }
    }

    fn recv() -> LzDestinationReceiveEvent {
        LzDestinationReceiveEvent {
            guid: GUID.into(),
            src_eid: STELLAR_TESTNET_EID,
            dst_eid: SEPOLIA_EID,
            network: NetworkId::Eip15511155111,
            tx_hash: "0xdst".into(),
            payload_hash: PHASH.into(),
            recipient: TO.into(),
            amount_received_ld: "500000".into(),
            fee: "0".into(),
            observed_at: "2026-12-17T00:00:05Z".into(),
        }
    }

    fn fixture(status: &str) -> LzScanFixture {
        let json = format!(
            r#"{{"guid":"{GUID}","pathway":{{"srcEid":40600,"dstEid":40161}},"status":{{"name":"{status}"}},"source":{{"tx":{{"txHash":"0xsrc"}}}},"destination":{{"tx":{{"txHash":"0xdst"}}}}}}"#
        );
        parse_lz_scan_fixture_json(&json).expect("valid fixture")
    }

    #[test]
    fn inflight_and_confirming_emit_pending_without_credit() {
        for status in ["INFLIGHT", "CONFIRMING"] {
            let res = observe_oft(&ctx(), &send(), &fixture(status), None).expect("observe");
            assert!(!res.disputed && res.facts.len() == 2);
            assert!(
                matches!(&res.facts[1], RailFact::Message(m, _) if m.outcome == Outcome::Pending)
            );
            assert!(!res.facts.iter().any(|f| matches!(f, RailFact::Credit(_))));
        }
    }

    #[test]
    fn delivered_verified_emits_credit_with_oft_v2_metadata() {
        let res =
            observe_oft(&ctx(), &send(), &fixture("DELIVERED"), Some(&recv())).expect("observe");
        assert!(!res.disputed && res.facts.len() == 3);
        assert!(matches!(
            &res.facts[1],
            RailFact::Message(m, Metadata::OftV2 { src_eid: 40600, dst_eid: 40161, .. })
                if m.outcome == Outcome::Confirmed
        ));
        assert!(matches!(
            &res.facts[2],
            RailFact::Credit(r) if r.actual == "500000" && r.beneficiary == TO
        ));
    }

    #[test]
    fn failed_and_blocked_emit_dispute_without_credit() {
        for (status, code) in [
            ("FAILED", "LZ_DELIVERY_FAILED"),
            ("BLOCKED", "LZ_DELIVERY_BLOCKED"),
        ] {
            let res = observe_oft(&ctx(), &send(), &fixture(status), None).expect("observe");
            assert!(res.disputed && res.dispute_code == Some(code));
            assert!(matches!(&res.facts[2], RailFact::Dispute(i) if i.code == code && !i.closed));
            assert!(!res.facts.iter().any(|f| matches!(f, RailFact::Credit(_))));
        }
    }

    #[test]
    fn guid_recipient_amount_and_eid_mismatches_emit_dispute() {
        let mut bad_guid = recv();
        bad_guid.guid = PHASH.into();
        assert_eq!(
            observe_oft(&ctx(), &send(), &fixture("DELIVERED"), Some(&bad_guid))
                .expect("ok")
                .dispute_code,
            Some("LZ_GUID_MISMATCH")
        );
        let mut bad_to = recv();
        bad_to.recipient = "0x000000000000000000000000000000000000dead".into();
        assert_eq!(
            observe_oft(&ctx(), &send(), &fixture("DELIVERED"), Some(&bad_to))
                .expect("ok")
                .dispute_code,
            Some("LZ_RECIPIENT_MISMATCH")
        );
        let mut bad_amt = recv();
        bad_amt.amount_received_ld = "1".into();
        assert_eq!(
            observe_oft(&ctx(), &send(), &fixture("DELIVERED"), Some(&bad_amt))
                .expect("ok")
                .dispute_code,
            Some("LZ_AMOUNT_MISMATCH")
        );
        let mut bad_eid = fixture("DELIVERED");
        bad_eid.dst_eid = 40162;
        let res = observe_oft(&ctx(), &send(), &bad_eid, Some(&recv())).expect("ok");
        assert!(
            res.disputed
                && res.dispute_code == Some("LZ_EID_MISMATCH")
                && matches!(&res.facts[2], RailFact::Dispute(_))
        );
    }

    #[test]
    fn parse_lz_scan_nested_status_does_not_shadow_top_level_delivered() {
        let json = format!(
            r#"{{"data":[{{"pathway":{{"srcEid":40600,"dstEid":40161}},"source":{{"status":"SUCCEEDED","tx":{{"txHash":"0xsrc"}}}},"destination":{{"tx":{{"txHash":"0xdst"}},"status":"SUCCEEDED"}},"guid":"{GUID}","status":{{"name":"DELIVERED","message":"Executor transaction confirmed"}}}}]}}"#
        );
        let parsed = parse_lz_scan_fixture_json(&json).expect("top-level DELIVERED");
        assert_eq!(parsed.status, LzDeliveryStatus::Delivered);
        assert_eq!(parsed.src_eid, 40600);
        assert_eq!(parsed.dst_eid, 40161);
        assert_eq!(parsed.dst_tx_hash.as_deref(), Some("0xdst"));
    }
}
