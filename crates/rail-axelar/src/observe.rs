use core::fmt;

use crate::command::{
    checked_derive_its_salt, decode_its_hub_transfer_payload, hex_encode_prefixed, keccak256,
    parse_canonical_amount, parse_evm_address, parse_hex32, sha256, AxelarError,
    AXELAR_SEPOLIA_CHAIN, AXELAR_STELLAR_CHAIN, ORBAX_RUNTIME_ASSET_ID, STELLAR_NATIVE_ASSET_ID,
};
use crate::registration::ManagerVerificationReport;
use orbitra_rail_common::{
    Amount, ChainTransaction, Incident, Metadata, NetworkId, Outcome, ProviderMessage, RailFact,
    Receipt, RouteId, Time, B32,
};

#[derive(Debug)]
pub enum ObserveAxelarError {
    Command(AxelarError),
    MalformedFixture(&'static str),
    InvalidStatus(String),
    MissingField(&'static str),
}

impl From<AxelarError> for ObserveAxelarError {
    fn from(err: AxelarError) -> Self {
        Self::Command(err)
    }
}

impl fmt::Display for ObserveAxelarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Command(err) => write!(f, "command error: {err}"),
            Self::MalformedFixture(msg) => write!(f, "malformed fixture: {msg}"),
            Self::InvalidStatus(status) => write!(f, "invalid axelar gmp status: {status}"),
            Self::MissingField(field) => write!(f, "missing fixture field: {field}"),
        }
    }
}

impl std::error::Error for ObserveAxelarError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxelarGmpStatus {
    SourceGatewayCalled,
    Approved,
    Executed,
    ExpressExecuted,
    Error,
    InsufficientFee,
}

impl AxelarGmpStatus {
    fn parse(raw: &str) -> Result<Self, ObserveAxelarError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "source_gateway_called" => Ok(Self::SourceGatewayCalled),
            "approved" => Ok(Self::Approved),
            "executed" => Ok(Self::Executed),
            "express_executed" => Ok(Self::ExpressExecuted),
            "error" => Ok(Self::Error),
            "insufficient_fee" => Ok(Self::InsufficientFee),
            _ => Err(ObserveAxelarError::InvalidStatus(raw.to_owned())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItsObservationContext {
    pub org_id: String,
    pub treasury_id: String,
    pub intent_id: String,
    pub observed_at: Time,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItsSourceEvent {
    pub source_chain: String,
    pub destination_chain: String,
    pub message_id: String,
    pub command_id: String,
    pub token_id: String,
    pub tx_hash: String,
    pub height: Amount,
    pub block_hash: String,
    pub payload_hash: String,
    pub recipient: String,
    pub amount: Amount,
    pub fee: Amount,
    pub observed_at: Time,
    pub hub_payload: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItsDestinationReceivedEvent {
    pub command_id: String,
    pub token_id: String,
    pub network: NetworkId,
    pub tx_hash: String,
    pub payload_hash: String,
    pub recipient: String,
    pub amount_received: Amount,
    pub fee: Amount,
    pub observed_at: Time,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AxelarGmpFixture {
    pub source_chain: String,
    pub destination_chain: String,
    pub message_id: String,
    pub command_id: Option<String>,
    pub payload_hash: Option<String>,
    pub status: AxelarGmpStatus,
}

#[derive(Debug, Clone)]
pub struct ItsObservationResult {
    pub command_id: B32,
    pub token_id: B32,
    pub status: AxelarGmpStatus,
    pub disputed: bool,
    pub dispute_code: Option<&'static str>,
    pub facts: Vec<RailFact>,
}

pub fn compute_command_id(source_chain: &str, message_id: &str) -> B32 {
    let mut preimage = Vec::with_capacity(source_chain.len() + 1 + message_id.len());
    preimage.extend_from_slice(source_chain.as_bytes());
    preimage.push(b'_');
    preimage.extend_from_slice(message_id.as_bytes());
    keccak256(&preimage)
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

fn extract_json_obj<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let val = find_json_field(src, key)?;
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

pub fn parse_axelar_gmp_fixture_json(input: &str) -> Result<AxelarGmpFixture, ObserveAxelarError> {
    let trimmed = input.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return Err(ObserveAxelarError::MalformedFixture("expected JSON object"));
    }
    let entry = extract_first_array_obj(trimmed, "data").unwrap_or(trimmed);
    let source_chain = extract_json_str(entry, "sourceChain")
        .or_else(|| extract_json_obj(entry, "call").and_then(|c| extract_json_str(c, "chain")))
        .or_else(|| extract_json_str(entry, "chain"))
        .ok_or(ObserveAxelarError::MissingField("sourceChain"))?;
    let destination_chain = extract_json_obj(entry, "interchain_transfer")
        .and_then(|it| extract_json_str(it, "destinationChain"))
        .or_else(|| {
            extract_json_obj(entry, "executed").and_then(|ex| extract_json_str(ex, "chain"))
        })
        .or_else(|| extract_json_str(entry, "destinationChain"))
        .ok_or(ObserveAxelarError::MissingField("destinationChain"))?;
    let message_id = extract_top_json_str(entry, "messageId")
        .or_else(|| extract_top_json_str(entry, "message_id"))
        .or_else(|| extract_top_json_str(entry, "id"))
        .or_else(|| extract_json_str(entry, "messageId"))
        .or_else(|| extract_json_str(entry, "id"))
        .ok_or(ObserveAxelarError::MissingField("messageId"))?;
    let status_raw = extract_top_json_str(entry, "status")
        .or_else(|| extract_top_json_str(entry, "simplified_status"))
        .or_else(|| extract_json_str(entry, "status"))
        .ok_or(ObserveAxelarError::MissingField("status"))?;
    let status = AxelarGmpStatus::parse(&status_raw)?;
    let command_id = extract_json_str(entry, "commandId");
    if let Some(ref cid) = command_id {
        parse_hex32(cid)?;
    }
    let payload_hash = extract_json_str(entry, "payloadHash");
    if let Some(ref ph) = payload_hash {
        parse_hex32(ph)?;
    }
    Ok(AxelarGmpFixture {
        source_chain,
        destination_chain,
        message_id,
        command_id,
        payload_hash,
        status,
    })
}

fn check_its_binding(
    src: &ItsSourceEvent,
    gmp: &AxelarGmpFixture,
    recv: Option<&ItsDestinationReceivedEvent>,
) -> Result<(B32, B32), &'static str> {
    if src.source_chain != AXELAR_STELLAR_CHAIN
        || gmp.source_chain != AXELAR_STELLAR_CHAIN
        || src.destination_chain != AXELAR_SEPOLIA_CHAIN
        || gmp.destination_chain != AXELAR_SEPOLIA_CHAIN
    {
        return Err("AXELAR_CHAIN_MISMATCH");
    }
    if src.message_id.is_empty() || src.message_id != gmp.message_id {
        return Err("AXELAR_MESSAGE_ID_MISMATCH");
    }
    let cmd_id = parse_hex32(&src.command_id).map_err(|_| "AXELAR_INVALID_COMMAND_ID")?;
    let derived_cmd = compute_command_id(&src.source_chain, &src.message_id);
    if cmd_id != derived_cmd {
        return Err("AXELAR_COMMAND_ID_MISMATCH");
    }
    if let Some(ref gmp_cid) = gmp.command_id {
        if parse_hex32(gmp_cid).map_err(|_| "AXELAR_INVALID_COMMAND_ID")? != cmd_id {
            return Err("AXELAR_COMMAND_ID_MISMATCH");
        }
    }
    let token_id = parse_hex32(&src.token_id).map_err(|_| "AXELAR_INVALID_TOKEN_ID")?;
    if token_id == [0u8; 32] {
        return Err("AXELAR_TOKEN_ID_MISMATCH");
    }
    let payload_hash = parse_hex32(&src.payload_hash).map_err(|_| "AXELAR_INVALID_PAYLOAD_HASH")?;
    if let Some(ref gmp_ph) = gmp.payload_hash {
        if parse_hex32(gmp_ph).map_err(|_| "AXELAR_INVALID_PAYLOAD_HASH")? != payload_hash {
            return Err("AXELAR_PAYLOAD_HASH_MISMATCH");
        }
    }
    let src_amount = parse_canonical_amount(&src.amount).map_err(|_| "AXELAR_AMOUNT_MISMATCH")?;
    if src_amount <= 0 {
        return Err("AXELAR_AMOUNT_MISMATCH");
    }
    let src_recipient =
        parse_evm_address(&src.recipient).map_err(|_| "AXELAR_INVALID_RECIPIENT")?;
    if let Some(ref raw_payload) = src.hub_payload {
        let decoded = decode_its_hub_transfer_payload(raw_payload)
            .map_err(|_| "AXELAR_PAYLOAD_DECODE_FAILED")?;
        if decoded.token_id != token_id {
            return Err("AXELAR_TOKEN_ID_MISMATCH");
        }
        if decoded.destination_address != src_recipient {
            return Err("AXELAR_RECIPIENT_MISMATCH");
        }
        if decoded.amount != src_amount {
            return Err("AXELAR_AMOUNT_MISMATCH");
        }
    }
    if let Some(r) = recv {
        if r.network != NetworkId::Eip15511155111 {
            return Err("AXELAR_CHAIN_MISMATCH");
        }
        if parse_hex32(&r.command_id).map_err(|_| "AXELAR_INVALID_COMMAND_ID")? != cmd_id {
            return Err("AXELAR_COMMAND_ID_MISMATCH");
        }
        if parse_hex32(&r.token_id).map_err(|_| "AXELAR_TOKEN_ID_MISMATCH")? != token_id {
            return Err("AXELAR_TOKEN_ID_MISMATCH");
        }
        if parse_hex32(&r.payload_hash).map_err(|_| "AXELAR_INVALID_PAYLOAD_HASH")? != payload_hash
        {
            return Err("AXELAR_PAYLOAD_HASH_MISMATCH");
        }
        if parse_evm_address(&r.recipient).map_err(|_| "AXELAR_INVALID_RECIPIENT")? != src_recipient
        {
            return Err("AXELAR_RECIPIENT_MISMATCH");
        }
        let recv_amount =
            parse_canonical_amount(&r.amount_received).map_err(|_| "AXELAR_AMOUNT_MISMATCH")?;
        if recv_amount != src_amount {
            return Err("AXELAR_AMOUNT_MISMATCH");
        }
    }
    Ok((cmd_id, token_id))
}

/// Registered ORBAX identity an observation must match (F05).
pub struct ItsBinding<'a> {
    pub report: &'a ManagerVerificationReport,
    pub epoch: B32,
}

/// Unbound legacy observation: checks internal consistency only, not which token was registered.
/// Test-only; production uses [`observe_its_bound`] or [`observe_its_unproven`].
#[cfg(test)]
pub fn observe_its(
    ctx: &ItsObservationContext,
    src: &ItsSourceEvent,
    gmp: &AxelarGmpFixture,
    recv_opt: Option<&ItsDestinationReceivedEvent>,
) -> Result<ItsObservationResult, ObserveAxelarError> {
    observe_its_inner(ctx, src, gmp, recv_opt, Ok(()))
}

/// No chain-proven destination credit: an executed claim is downgraded to pending (UNKNOWN),
/// so it can never emit a Credit.
pub fn observe_its_unproven(
    ctx: &ItsObservationContext,
    src: &ItsSourceEvent,
    gmp: &AxelarGmpFixture,
) -> Result<ItsObservationResult, ObserveAxelarError> {
    let mut g = gmp.clone();
    if matches!(
        g.status,
        AxelarGmpStatus::Executed | AxelarGmpStatus::ExpressExecuted
    ) {
        g.status = AxelarGmpStatus::Approved;
    }
    observe_its_inner(ctx, src, &g, None, Ok(()))
}

fn check_registered_binding(
    src: &ItsSourceEvent,
    recv_opt: Option<&ItsDestinationReceivedEvent>,
    recv_token: Option<[u8; 20]>,
    binding: &ItsBinding<'_>,
) -> Result<(), &'static str> {
    if checked_derive_its_salt(&binding.epoch).map_err(|_| "AXELAR_STALE_EPOCH")?
        != binding.report.salt
    {
        return Err("AXELAR_STALE_EPOCH");
    }
    if parse_hex32(&src.token_id).map_err(|_| "AXELAR_INVALID_TOKEN_ID")? != binding.report.token_id
    {
        return Err("AXELAR_TOKEN_ID_MISMATCH");
    }
    // A GMP status alone proves a message, not an ITS transfer: require the hub transfer payload.
    if src.hub_payload.is_none() {
        return Err("AXELAR_MESSAGE_ONLY_PROOF");
    }
    if recv_opt.is_some() && recv_token != Some(binding.report.sepolia_token) {
        return Err("AXELAR_MINT_MISMATCH");
    }
    Ok(())
}

/// Like [`observe_its`], but also requires the registered ORBAX token id, current epoch, ITS
/// transfer payload and (when received) the registered Sepolia token as the minted asset.
pub fn observe_its_bound(
    ctx: &ItsObservationContext,
    src: &ItsSourceEvent,
    gmp: &AxelarGmpFixture,
    recv_opt: Option<&ItsDestinationReceivedEvent>,
    recv_token: Option<[u8; 20]>,
    binding: &ItsBinding<'_>,
) -> Result<ItsObservationResult, ObserveAxelarError> {
    let extra = check_registered_binding(src, recv_opt, recv_token, binding);
    observe_its_inner(ctx, src, gmp, recv_opt, extra)
}

fn observe_its_inner(
    ctx: &ItsObservationContext,
    src: &ItsSourceEvent,
    gmp: &AxelarGmpFixture,
    recv_opt: Option<&ItsDestinationReceivedEvent>,
    extra: Result<(), &'static str>,
) -> Result<ItsObservationResult, ObserveAxelarError> {
    let command_id = parse_hex32(&src.command_id)?;
    let token_id = parse_hex32(&src.token_id)?;
    let _ = parse_canonical_amount(&src.height)?;
    let _ = parse_canonical_amount(&src.fee)?;
    let cmd_hex = hex_encode_prefixed(&command_id);
    let payload_hex = hex_encode_prefixed(&parse_hex32(&src.payload_hash)?);
    let source_tx_id = format!("axl-src-{}", src.tx_hash);
    let message_id = format!("axl-msg-{cmd_hex}");

    let dispute_code = match check_its_binding(src, gmp, recv_opt) {
        Err(code) => Some(code),
        Ok(_) if extra.is_err() => extra.err(),
        Ok(_) => match gmp.status {
            AxelarGmpStatus::SourceGatewayCalled | AxelarGmpStatus::Approved => None,
            AxelarGmpStatus::Executed | AxelarGmpStatus::ExpressExecuted if recv_opt.is_some() => {
                None
            }
            AxelarGmpStatus::Executed | AxelarGmpStatus::ExpressExecuted => {
                Some("AXELAR_MISSING_DESTINATION_RECEIPT")
            }
            AxelarGmpStatus::Error => Some("AXELAR_GMP_ERROR"),
            AxelarGmpStatus::InsufficientFee => Some("AXELAR_INSUFFICIENT_FEE"),
        },
    };

    let outcome = if dispute_code.is_some() {
        Outcome::Failed
    } else if matches!(
        gmp.status,
        AxelarGmpStatus::Executed | AxelarGmpStatus::ExpressExecuted
    ) {
        Outcome::Confirmed
    } else {
        Outcome::Pending
    };

    let mut facts = vec![
        RailFact::Source(ChainTransaction {
            id: source_tx_id.clone(),
            org_id: ctx.org_id.clone(),
            network: NetworkId::StellarTestnet,
            tx_hash: src.tx_hash.clone(),
            height: src.height.clone(),
            block_hash: src.block_hash.clone(),
            result: Outcome::Confirmed,
            fee_asset: STELLAR_NATIVE_ASSET_ID.to_owned(),
            fee: src.fee.clone(),
            observed_at: src.observed_at.clone(),
        }),
        RailFact::Message(
            ProviderMessage {
                id: message_id.clone(),
                org_id: ctx.org_id.clone(),
                intent_id: ctx.intent_id.clone(),
                route: RouteId::ItsStellarSepoliaOrbaxV1,
                source_tx_id,
                message_key: cmd_hex.clone(),
                payload_hash: payload_hex,
                outcome,
            },
            Metadata::ItsV1 {
                command_id,
                token_id,
            },
        ),
    ];

    match (dispute_code, gmp.status, recv_opt) {
        (Some(code), _, _) => {
            let evidence = sha256(format!("{code}:{cmd_hex}:{}", src.message_id).as_bytes());
            facts.push(RailFact::Dispute(Incident {
                id: format!("axl-inc-{cmd_hex}"),
                org_id: ctx.org_id.clone(),
                treasury_id: ctx.treasury_id.clone(),
                code: code.to_owned(),
                evidence_id: hex_encode_prefixed(&evidence),
                opened_at: ctx.observed_at.clone(),
                closed: false,
            }));
        }
        (None, AxelarGmpStatus::Executed | AxelarGmpStatus::ExpressExecuted, Some(recv)) => {
            let _ = parse_canonical_amount(&recv.fee)?;
            let beneficiary = hex_encode_prefixed(&parse_evm_address(&recv.recipient)?);
            facts.push(RailFact::Credit(Receipt {
                id: format!("axl-rcpt-{cmd_hex}"),
                org_id: ctx.org_id.clone(),
                intent_id: ctx.intent_id.clone(),
                message_id,
                tx_id: recv.tx_hash.clone(),
                asset: ORBAX_RUNTIME_ASSET_ID.to_owned(),
                actual: recv.amount_received.clone(),
                fee: recv.fee.clone(),
                beneficiary,
                observed_at: recv.observed_at.clone(),
            }));
        }
        _ => {}
    }

    Ok(ItsObservationResult {
        command_id,
        token_id,
        status: gmp.status,
        disputed: dispute_code.is_some(),
        dispute_code,
        facts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN_ID: &str = "0x9999999999999999999999999999999999999999999999999999999999999999";
    const PHASH: &str = "0x7777777777777777777777777777777777777777777777777777777777777777";
    const TO: &str = "0xabcdef0123456789abcdef0123456789abcdef01";
    const MSG_ID: &str = "txhash-1-0";

    fn cmd_hex() -> String {
        hex_encode_prefixed(&compute_command_id(AXELAR_STELLAR_CHAIN, MSG_ID))
    }

    fn ctx() -> ItsObservationContext {
        ItsObservationContext {
            org_id: "org-1".into(),
            treasury_id: "trs-1".into(),
            intent_id: "int-1".into(),
            observed_at: "2026-12-17T00:10:00Z".into(),
        }
    }

    fn src() -> ItsSourceEvent {
        ItsSourceEvent {
            source_chain: AXELAR_STELLAR_CHAIN.into(),
            destination_chain: AXELAR_SEPOLIA_CHAIN.into(),
            message_id: MSG_ID.into(),
            command_id: cmd_hex(),
            token_id: TOKEN_ID.into(),
            tx_hash: "0xsrc".into(),
            height: "55".into(),
            block_hash: "0xblk".into(),
            payload_hash: PHASH.into(),
            recipient: TO.into(),
            amount: "100000".into(),
            fee: "817022".into(),
            observed_at: "2026-12-17T00:09:00Z".into(),
            hub_payload: None,
        }
    }

    fn recv() -> ItsDestinationReceivedEvent {
        ItsDestinationReceivedEvent {
            command_id: cmd_hex(),
            token_id: TOKEN_ID.into(),
            network: NetworkId::Eip15511155111,
            tx_hash: "0xdst".into(),
            payload_hash: PHASH.into(),
            recipient: TO.into(),
            amount_received: "100000".into(),
            fee: "0".into(),
            observed_at: "2026-12-17T00:09:40Z".into(),
        }
    }

    fn gmp(status: &str) -> AxelarGmpFixture {
        let cid = cmd_hex();
        let json = format!(
            r#"{{"sourceChain":"{AXELAR_STELLAR_CHAIN}","destinationChain":"{AXELAR_SEPOLIA_CHAIN}","messageId":"{MSG_ID}","commandId":"{cid}","payloadHash":"{PHASH}","status":"{status}"}}"#
        );
        parse_axelar_gmp_fixture_json(&json).expect("valid fixture")
    }

    #[test]
    fn approved_is_pending_without_credit_while_executed_credits() {
        for status in ["source_gateway_called", "approved"] {
            let res = observe_its(&ctx(), &src(), &gmp(status), None).expect("observe");
            assert!(!res.disputed && res.facts.len() == 2);
            assert!(
                matches!(&res.facts[1], RailFact::Message(m, _) if m.outcome == Outcome::Pending)
            );
            assert!(!res.facts.iter().any(|f| matches!(f, RailFact::Credit(_))));
        }

        let done = observe_its(&ctx(), &src(), &gmp("executed"), Some(&recv())).expect("observe");
        assert!(!done.disputed && done.facts.len() == 3);
        assert!(matches!(
            &done.facts[1],
            RailFact::Message(m, Metadata::ItsV1 { .. }) if m.outcome == Outcome::Confirmed
        ));
        assert!(matches!(
            &done.facts[2],
            RailFact::Credit(c) if c.asset == ORBAX_RUNTIME_ASSET_ID && c.actual == "100000" && c.beneficiary == TO
        ));
    }

    #[test]
    fn token_id_mismatch_and_insufficient_fee_emit_dispute() {
        let mut bad_recv = recv();
        bad_recv.token_id = PHASH.into();
        let res = observe_its(&ctx(), &src(), &gmp("executed"), Some(&bad_recv)).expect("observe");
        assert!(res.disputed && res.dispute_code == Some("AXELAR_TOKEN_ID_MISMATCH"));
        assert!(matches!(&res.facts[2], RailFact::Dispute(i) if !i.closed));

        let fee_res = observe_its(&ctx(), &src(), &gmp("insufficient_fee"), None).expect("observe");
        assert!(fee_res.disputed && fee_res.dispute_code == Some("AXELAR_INSUFFICIENT_FEE"));
    }
}
