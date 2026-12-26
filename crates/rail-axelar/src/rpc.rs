use crate::command::{
    decode_its_hub_transfer_payload, frozen_sepolia_its, hex_encode_prefixed, keccak256,
    parse_canonical_amount, parse_evm_address, parse_hex32, sha256, AXELAR_SEPOLIA_CHAIN,
    AXELAR_STELLAR_CHAIN, ORBAX_RUNTIME_ASSET_ID, QUOTE_VALID_SECONDS, STELLAR_TESTNET_PASSPHRASE,
};
use crate::observe::{
    compute_command_id, observe_its_bound, observe_its_unproven, parse_axelar_gmp_fixture_json,
    AxelarGmpStatus, ItsBinding, ItsDestinationReceivedEvent, ItsObservationContext,
    ItsSourceEvent,
};
use crate::registration::ManagerVerificationReport;
use crate::{ItsPrepareFixtureParams, ItsQuoteFixtureParams, ItsRail};
use orbitra_rail_common::{
    evm_block_finalized, insert_destination_tx, Action, BoundIntent, ChainTransaction, DomainError,
    EvidenceLevel, NetworkId, Phase, Prepared, Quote, QuoteRequest, RailFact, RailV1,
    RouteCapability, RouteId,
};
use serde_json::{json, Value};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DEFAULT_AXELARSCAN_TESTNET_URL: &str = "https://testnet.api.axelarscan.io";
pub const DEFAULT_SOROBAN_TESTNET_RPC: &str = "https://soroban-testnet.stellar.org";
pub const DEFAULT_HTTP_TIMEOUT_SECS: u64 = 10;

#[derive(Clone, Debug)]
pub struct AxelarRpcConfig {
    pub axelarscan_base_url: String,
    pub soroban_rpc_url: String,
    pub sepolia_rpc_url: String,
    pub timeout: Duration,
    pub retry_delays: Vec<Duration>,
    pub its_gateway: String,
    /// Registered ORBAX identity (token id, salt, Sepolia token); without it nothing completes.
    pub registration: Option<ManagerVerificationReport>,
    pub epoch: [u8; 32],
    pub token_id: [u8; 32],
    pub org_id: String,
    pub policy_native_cap: i128,
}

impl Default for AxelarRpcConfig {
    fn default() -> Self {
        Self {
            axelarscan_base_url: DEFAULT_AXELARSCAN_TESTNET_URL.to_owned(),
            soroban_rpc_url: DEFAULT_SOROBAN_TESTNET_RPC.to_owned(),
            sepolia_rpc_url: String::new(),
            timeout: Duration::from_secs(DEFAULT_HTTP_TIMEOUT_SECS),
            retry_delays: vec![
                Duration::from_secs(2),
                Duration::from_secs(4),
                Duration::from_secs(8),
                Duration::from_secs(16),
                Duration::from_secs(30),
            ],
            its_gateway: String::new(),
            registration: None,
            epoch: [0u8; 32],
            token_id: [0u8; 32],
            org_id: String::new(),
            policy_native_cap: 5_000_000,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LiveItsRail {
    cfg: AxelarRpcConfig,
    http: reqwest::Client,
}

impl LiveItsRail {
    pub fn new(cfg: AxelarRpcConfig) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .timeout(cfg.timeout)
            .user_agent("orbitra-rail-axelar/0.1.0")
            .build()
            .map_err(|e| format!("reqwest client build: {e}"))?;
        Ok(Self { cfg, http })
    }

    async fn send_with_retry<F, Fut>(&self, mut make_req: F) -> Result<String, String>
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = Result<reqwest::Response, reqwest::Error>>,
    {
        let delays = self
            .cfg
            .retry_delays
            .iter()
            .copied()
            .map(Some)
            .chain(std::iter::once(None));
        let mut last_err = String::from("no attempts executed");
        for next_delay in delays {
            match make_req().await {
                Ok(resp) => {
                    let status = resp.status();
                    let retry_after = resp
                        .headers()
                        .get(reqwest::header::RETRY_AFTER)
                        .and_then(|h| h.to_str().ok())
                        .and_then(|s| s.trim().parse::<u64>().ok())
                        .map(Duration::from_secs);
                    let body = resp.text().await.unwrap_or_default();
                    if status.is_success() {
                        return Ok(body);
                    }
                    last_err = format!("http {status}: {body}");
                    if !(status.as_u16() == 429 || status.is_server_error()) {
                        return Err(last_err);
                    }
                    let Some(default_delay) = next_delay else {
                        return Err(last_err);
                    };
                    let delay = retry_after
                        .unwrap_or(default_delay)
                        .min(Duration::from_secs(30));
                    tokio::time::sleep(delay).await;
                }
                Err(err) => {
                    last_err = format!("transport error: {err}");
                    let Some(delay) = next_delay else {
                        return Err(last_err);
                    };
                    tokio::time::sleep(delay).await;
                }
            }
        }
        Err(last_err)
    }

    pub async fn observe_live(&self, tx: &ChainTransaction) -> Result<Vec<RailFact>, String> {
        let base = self.cfg.axelarscan_base_url.trim_end_matches('/');
        let url = format!("{base}/gmp/searchGMP");
        let payload = json!({ "txHash": tx.tx_hash, "size": 1 });
        let body = self
            .send_with_retry(|| self.http.post(&url).json(&payload).send())
            .await?;
        let mut gmp = parse_axelar_gmp_fixture_json(&body).map_err(|e| e.to_string())?;
        // A Stellar message id is `0x<tx hash>-<event index>`; any other record is another transfer.
        let own = format!("0x{}-", tx.tx_hash.trim_start_matches("0x")).to_ascii_lowercase();
        if !gmp.message_id.to_ascii_lowercase().starts_with(&own) {
            return Err("Axelarscan answered for another source transaction".to_owned());
        }
        let parsed = parse_axelar_its_fields(&body)?;
        let (token_id, recipient, amount) = (parsed.token_id, parsed.recipient, parsed.amount);
        let mut executed_chain = parsed.executed_chain;
        let mut executed_tx_hash = parsed.executed_tx_hash;

        // Two-hop Axelar Stellar ITS Hub relay (stellar -> axelar -> ethereum-sepolia):
        // follow executed.childMessageIDs[0] when Hop 1 lands on the axelar cosmos hub.
        // The Sepolia command id belongs to that child message; Axelar assigns it, so it cannot be derived.
        // shortcut: the link and the id are Axelarscan's word (the log's sender, token, recipient and
        // amount are still checked); verify ContractCallApproved on the Sepolia gateway if that is not enough.
        let mut hub_command = None;
        let mut child_body_opt: Option<String> = None;
        if executed_chain.as_deref() == Some("axelar") {
            if let Some(child_id) = first_entry_str(&body, "/executed/childMessageIDs/0") {
                let child_payload = json!({ "messageId": child_id, "size": 1 });
                if let Ok(child_body) = self
                    .send_with_retry(|| self.http.post(&url).json(&child_payload).send())
                    .await
                {
                    // Only the record that is that child, and names this message as its parent.
                    let linked = first_entry_str(&child_body, "/call/parentMessageID")
                        .is_some_and(|p| p.eq_ignore_ascii_case(&gmp.message_id));
                    let child = parse_axelar_gmp_fixture_json(&child_body)
                        .ok()
                        .filter(|c| linked && c.message_id.eq_ignore_ascii_case(&child_id));
                    if let Some(child_gmp) = child {
                        gmp.status = child_gmp.status;
                        let (c_exec_chain, c_exec_tx) = parse_axelar_its_fields(&child_body)
                            .map(|p| (p.executed_chain, p.executed_tx_hash))
                            .unwrap_or_else(|_| {
                                let v: Value =
                                    serde_json::from_str(&child_body).unwrap_or(Value::Null);
                                let e = v
                                    .get("data")
                                    .and_then(Value::as_array)
                                    .and_then(|a| a.first())
                                    .unwrap_or(&v);
                                (
                                    e.pointer("/executed/chain")
                                        .and_then(Value::as_str)
                                        .map(ToOwned::to_owned),
                                    e.pointer("/executed/transactionHash")
                                        .and_then(Value::as_str)
                                        .map(ToOwned::to_owned),
                                )
                            });
                        executed_chain = c_exec_chain;
                        executed_tx_hash = c_exec_tx;
                        child_body_opt = Some(child_body);
                        hub_command = child_gmp
                            .command_id
                            .as_deref()
                            .and_then(|c| parse_hex32(c).ok());
                    } else {
                        gmp.status = AxelarGmpStatus::Approved;
                        executed_chain = None;
                        executed_tx_hash = None;
                    }
                }
            }
        }
        let _ = &child_body_opt;

        let cmd_id = compute_command_id(AXELAR_STELLAR_CHAIN, &gmp.message_id);
        let cmd_hex = hex_encode_prefixed(&cmd_id);
        let effective_cmd_id = gmp.command_id.clone().unwrap_or(cmd_hex);
        let effective_payload_hash = gmp
            .payload_hash
            .clone()
            .unwrap_or_else(|| tx.block_hash.clone());
        let mut src = ItsSourceEvent {
            source_chain: AXELAR_STELLAR_CHAIN.to_owned(),
            destination_chain: AXELAR_SEPOLIA_CHAIN.to_owned(),
            message_id: gmp.message_id.clone(),
            command_id: effective_cmd_id.clone(),
            token_id: token_id.clone(),
            tx_hash: tx.tx_hash.clone(),
            height: tx.height.clone(),
            block_hash: tx.block_hash.clone(),
            payload_hash: effective_payload_hash.clone(),
            recipient: recipient.clone(),
            amount: amount.clone(),
            fee: tx.fee.clone(),
            observed_at: tx.observed_at.clone(),
            hub_payload: None,
        };
        src.hub_payload = extract_hub_payload(&body);
        let dest_executed = executed_chain.as_deref() == Some(AXELAR_SEPOLIA_CHAIN);
        let ctx = ItsObservationContext {
            org_id: tx.org_id.clone(),
            treasury_id: tx.org_id.clone(),
            intent_id: tx.id.clone(),
            observed_at: tx.observed_at.clone(),
        };
        // Destination evidence comes only from Sepolia chain reads, never from the request or scan.
        let reg = self.cfg.registration.as_ref();
        let chain = match (
            reg,
            dest_executed
                && matches!(
                    gmp.status,
                    AxelarGmpStatus::Executed | AxelarGmpStatus::ExpressExecuted
                ),
            executed_tx_hash.as_deref().filter(|s| !s.trim().is_empty()),
        ) {
            (Some(_), true, Some(dst_tx)) if gmp.payload_hash.is_some() => self
                .read_sepolia_credit(&src, hub_command.unwrap_or(cmd_id), dst_tx, &tx.observed_at)
                .await
                .ok(),
            _ => None,
        };
        let res = match (reg, &chain) {
            (Some(report), Some(c)) => {
                let binding = ItsBinding {
                    report,
                    epoch: self.cfg.epoch,
                };
                observe_its_bound(&ctx, &src, &gmp, Some(&c.recv), Some(c.token), &binding)
            }
            _ => observe_its_unproven(&ctx, &src, &gmp),
        };
        res.map(|r| {
            let mut facts = r.facts;
            // One destination command pays one intent: the receipt primary key rejects a second use.
            let paid = hex_encode_prefixed(&hub_command.unwrap_or(cmd_id));
            for f in &mut facts {
                if let RailFact::Credit(receipt) = f {
                    receipt.id = format!("axl-rcpt-{paid}");
                }
            }
            if let Some(c) = &chain {
                insert_destination_tx(&mut facts, tx, &c.recv.tx_hash, c.height, &c.block_hash);
            }
            facts
        })
        .map_err(|e| e.to_string())
    }

    async fn eth_rpc(&self, method: &str, params: Value) -> Result<Value, String> {
        let rpc_url = self.cfg.sepolia_rpc_url.trim();
        if rpc_url.is_empty() {
            return Err("sepolia rpc not configured".to_owned());
        }
        let p = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        let body = self
            .send_with_retry(|| self.http.post(rpc_url).json(&p).send())
            .await?;
        let val: Value = serde_json::from_str(&body).map_err(|e| format!("sepolia JSON: {e}"))?;
        match val.get("result") {
            Some(r) if !r.is_null() => Ok(r.clone()),
            _ => Err(format!("sepolia {method}: no result")),
        }
    }

    async fn sepolia_block(&self, tag: &str) -> Result<(u64, String), String> {
        let b = self
            .eth_rpc("eth_getBlockByNumber", json!([tag, false]))
            .await?;
        let field = |k: &str| b.get(k).and_then(Value::as_str).ok_or("incomplete block");
        Ok((hex_u64(field("number")?)?, field("hash")?.to_owned()))
    }

    /// Err (UNKNOWN) until the receipt's block is canonical and at or below the finalized head.
    async fn require_finalized(&self, height: u64, block_hash: &str) -> Result<(), String> {
        let (head, _) = self.sepolia_block("finalized").await?;
        let (_, canonical) = self.sepolia_block(&format!("0x{height:x}")).await?;
        if evm_block_finalized(height, block_hash, head, &canonical) {
            Ok(())
        } else {
            Err("destination block not finalized".to_owned())
        }
    }

    /// Derive the credit from a finalized Sepolia receipt: ITS `InterchainTransferReceived` plus the
    /// registered token's single matching `Transfer` from zero. Any gap or ambiguity is an Err
    /// (UNKNOWN).
    async fn read_sepolia_credit(
        &self,
        src: &ItsSourceEvent,
        cmd: [u8; 32],
        dst_tx: &str,
        observed_at: &str,
    ) -> Result<SepoliaCredit, String> {
        let its = frozen_sepolia_its().map_err(|e| format!("{e:?}"))?;
        let receipt = self
            .eth_rpc("eth_getTransactionReceipt", json!([dst_tx]))
            .await?;
        if receipt
            .get("status")
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase)
            .as_deref()
            != Some("0x1")
        {
            return Err("destination tx not successful".to_owned());
        }
        let block_hash = receipt
            .get("blockHash")
            .and_then(Value::as_str)
            .ok_or("no blockHash")?;
        let block_no = hex_u64(
            receipt
                .get("blockNumber")
                .and_then(Value::as_str)
                .ok_or("no blockNumber")?,
        )?;
        self.require_finalized(block_no, block_hash).await?;
        let logs = receipt
            .get("logs")
            .and_then(Value::as_array)
            .ok_or("no logs")?;
        let topic = |l: &Value, i: usize| -> Option<[u8; 32]> {
            parse_hex32(l.get("topics")?.get(i)?.as_str()?).ok()
        };
        let word = |l: &Value, i: usize| -> Option<[u8; 32]> {
            let d = hex_bytes(l.get("data")?.as_str()?)?;
            d.get(i * 32..i * 32 + 32)?.try_into().ok()
        };
        let emitter =
            |l: &Value| -> Option<[u8; 20]> { parse_evm_address(l.get("address")?.as_str()?).ok() };
        let t_its = keccak256(
            b"InterchainTransferReceived(bytes32,bytes32,string,bytes,address,uint256,bytes32)",
        );
        let t_transfer = keccak256(b"Transfer(address,address,uint256)");
        let its_log = logs
            .iter()
            .find(|l| {
                emitter(l) == Some(its) && topic(l, 0) == Some(t_its) && topic(l, 1) == Some(cmd)
            })
            .ok_or("no InterchainTransferReceived for commandId from the frozen Sepolia ITS")?;
        // The event must name the Stellar chain and sender of this payload.
        let data = its_log
            .get("data")
            .and_then(Value::as_str)
            .and_then(hex_bytes)
            .ok_or("no ITS log data")?;
        let sender = src
            .hub_payload
            .as_deref()
            .and_then(|p| decode_its_hub_transfer_payload(p).ok())
            .ok_or("no ITS hub payload")?
            .source_address;
        if abi_bytes(&data, 0) != Some(AXELAR_STELLAR_CHAIN.as_bytes())
            || abi_bytes(&data, 32) != Some(&sender[..])
        {
            return Err("ITS credit is not from this source".to_owned());
        }
        let token_id = topic(its_log, 2).ok_or("no tokenId topic")?;
        let dest_b = topic(its_log, 3).ok_or("no destination topic")?;
        if dest_b[..12] != [0u8; 12] {
            return Err("destination topic not an address".to_owned());
        }
        let dest: [u8; 20] = dest_b[12..].try_into().map_err(|_| "dest")?;
        let amount_w = word(its_log, 2).ok_or("no amount word")?;
        if amount_w[..16] != [0u8; 16] {
            return Err("amount exceeds u128".to_owned());
        }
        let amount = i128::try_from(u128::from_be_bytes(
            amount_w[16..].try_into().map_err(|_| "amt")?,
        ))
        .map_err(|_| "amount exceeds i128")?;
        let token = self
            .cfg
            .registration
            .as_ref()
            .ok_or("no registered token")?
            .sepolia_token;
        // Two equal mints in one transaction cannot be told apart.
        let mints = logs
            .iter()
            .filter(|l| {
                emitter(l) == Some(token)
                    && topic(l, 0) == Some(t_transfer)
                    && topic(l, 1) == Some([0u8; 32])
                    && topic(l, 2) == Some(dest_b)
                    && word(l, 0) == Some(amount_w)
            })
            .count();
        if mints != 1 {
            return Err(format!("{mints} token transfers match the credited amount"));
        }
        Ok(SepoliaCredit {
            recv: ItsDestinationReceivedEvent {
                command_id: src.command_id.clone(),
                token_id: hex_encode_prefixed(&token_id),
                network: NetworkId::Eip15511155111,
                tx_hash: dst_tx.to_owned(),
                payload_hash: src.payload_hash.clone(),
                recipient: hex_encode_prefixed(&dest),
                amount_received: amount.to_string(),
                fee: "0".to_owned(),
                observed_at: observed_at.to_owned(),
            },
            token,
            height: block_no,
            block_hash: block_hash.to_owned(),
        })
    }

    async fn fetch_its_native_fee(&self, gross: i128) -> Result<i128, String> {
        let base = self.cfg.axelarscan_base_url.trim_end_matches('/');
        if base.is_empty() || self.cfg.token_id == [0u8; 32] {
            return Err("axelarscan_base_url or token_id not configured".to_owned());
        }
        let url = format!("{base}/gmp/estimateITSFee");
        let payload = json!({
            "sourceChain": AXELAR_STELLAR_CHAIN,
            "destinationChain": AXELAR_SEPOLIA_CHAIN,
            "tokenId": hex_encode_prefixed(&self.cfg.token_id),
            "amount": gross.to_string(),
        });
        let body = self
            .send_with_retry(|| self.http.post(&url).json(&payload).send())
            .await?;
        let val: Value =
            serde_json::from_str(&body).map_err(|e| format!("axelar fee JSON: {e}"))?;
        let fee_raw = if val.is_u64() || val.is_string() {
            &val
        } else {
            val.get("totalFee")
                .or_else(|| val.get("xlmStroops"))
                .or_else(|| val.get("result").and_then(|r| r.get("totalFee")))
                .ok_or_else(|| "missing totalFee in Axelar estimateITSFee response".to_owned())?
        };
        let fee = if let Some(u) = fee_raw.as_u64() {
            i128::from(u)
        } else if let Some(s) = fee_raw.as_str() {
            s.trim()
                .parse::<i128>()
                .map_err(|_| "invalid totalFee string".to_owned())?
        } else {
            return Err("unsupported totalFee type".to_owned());
        };
        if fee <= 0 {
            return Err("estimated Axelar ITS fee must be positive".to_owned());
        }
        Ok(fee)
    }
}

impl RailV1 for LiveItsRail {
    async fn capabilities(&self) -> Result<Vec<RouteCapability>, DomainError> {
        let base = self.cfg.axelarscan_base_url.trim_end_matches('/');
        let url = format!("{base}/gmp/searchGMP");
        let probe = json!({ "size": 1 });
        let axelar_ok = if base.is_empty() {
            false
        } else {
            self.send_with_retry(|| self.http.post(&url).json(&probe).send())
                .await
                .is_ok()
        };
        let soroban_payload = json!({"jsonrpc": "2.0", "id": 1, "method": "getHealth"});
        let soroban_ok = if self.cfg.soroban_rpc_url.trim().is_empty() {
            false
        } else {
            self.send_with_retry(|| {
                self.http
                    .post(&self.cfg.soroban_rpc_url)
                    .json(&soroban_payload)
                    .send()
            })
            .await
            .and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| e.to_string()))
            .map(|v| {
                v.get("result")
                    .and_then(|r| r.get("status"))
                    .and_then(Value::as_str)
                    == Some("healthy")
            })
            .unwrap_or(false)
        };
        let configured = !self.cfg.its_gateway.trim().is_empty() && self.cfg.token_id != [0u8; 32];
        let ready =
            axelar_ok && soroban_ok && !self.cfg.sepolia_rpc_url.trim().is_empty() && configured;
        Ok(vec![RouteCapability {
            route: RouteId::ItsStellarSepoliaOrbaxV1,
            source: NetworkId::StellarTestnet,
            destination: NetworkId::Eip15511155111,
            asset: ORBAX_RUNTIME_ASSET_ID.to_owned(),
            destination_asset: ORBAX_RUNTIME_ASSET_ID.to_owned(),
            actions: vec![Action::Transfer],
            evidence: EvidenceLevel::Unverified,
            available: ready,
            reason: format!(
                "Live Axelar ITS check (axelarscan={axelar_ok}, soroban={soroban_ok}, configured={configured})"
            ),
            checked_at: format_now_rfc3339(),
        }])
    }

    async fn quote(&self, req: QuoteRequest) -> Result<Quote, DomainError> {
        let gross = ItsRail::validate_quote_request(&req).map_err(|_| DomainError::Unavailable)?;
        let quoted_xlm_stroops = self
            .fetch_its_native_fee(gross)
            .await
            .map_err(|_| DomainError::Unavailable)?;
        let cap = if self.cfg.policy_native_cap > 0 {
            self.cfg.policy_native_cap
        } else {
            return Err(DomainError::Unavailable);
        };
        let now = now_unix_secs();
        let org_id = if self.cfg.org_id.trim().is_empty() {
            derive_uuid_from_parts("axl:org", &[req.treasury_id.as_bytes()], 0)
        } else {
            self.cfg.org_id.trim().to_owned()
        };
        let quote_id = derive_uuid_from_parts(
            "axl:quote",
            &[
                org_id.as_bytes(),
                &self.cfg.token_id,
                req.gross.as_bytes(),
                req.beneficiary.as_bytes(),
            ],
            now,
        );
        let params = ItsQuoteFixtureParams {
            quote_id,
            org_id,
            destination_asset: ORBAX_RUNTIME_ASSET_ID.to_owned(),
            quoted_xlm_stroops,
            policy_native_cap: Some(cap),
            policy_fee_cap: Some(0),
            policy_minimum: Some(1),
            quoted_at: format_unix_rfc3339(now),
            expires_at: format_unix_rfc3339(now + QUOTE_VALID_SECONDS),
            now: format_unix_rfc3339(now + 1),
        };
        ItsRail::quote_fixture(&req, &params).map_err(|_| DomainError::Unavailable)
    }

    async fn prepare(&self, intent: BoundIntent) -> Result<Prepared, DomainError> {
        if self.cfg.token_id == [0u8; 32]
            || self.cfg.its_gateway.trim().is_empty()
            || self.cfg.axelarscan_base_url.trim().is_empty()
        {
            return Err(DomainError::Unavailable);
        }
        let quoted_xlm_stroops = self
            .fetch_its_native_fee(intent.gross)
            .await
            .map_err(|_| DomainError::Unavailable)?;
        let cap = if self.cfg.policy_native_cap > 0 {
            self.cfg.policy_native_cap
        } else {
            return Err(DomainError::Unavailable);
        };
        let now = now_unix_secs();
        let nonce_hex = hex_encode_prefixed(&intent.nonce);
        let message_id = format!("axl-msg-{}-{now}", nonce_hex.trim_start_matches("0x"));
        let command_id = compute_command_id(AXELAR_STELLAR_CHAIN, &message_id);
        let params = ItsPrepareFixtureParams {
            token_id: self.cfg.token_id,
            command_id,
            message_id,
            expected_epoch: intent.epoch,
            expected_source_asset: ORBAX_RUNTIME_ASSET_ID.to_owned(),
            expected_destination_asset: ORBAX_RUNTIME_ASSET_ID.to_owned(),
            quoted_xlm_stroops,
            policy_native_cap: Some(cap),
            now_unix: now,
        };
        let built =
            ItsRail::prepare_fixture(&intent, &params).map_err(|_| DomainError::Unavailable)?;
        let _ = STELLAR_TESTNET_PASSPHRASE;
        let id = derive_uuid_from_parts(
            "axl:prepare",
            &[&self.cfg.token_id, &command_id, &intent.nonce],
            now,
        );
        let exp_unix = intent.deadline.min(now + 600);
        Ok(Prepared {
            id,
            phase: Phase::Dispatch,
            network: NetworkId::StellarTestnet,
            signer: intent.proposer,
            unsigned: hex_encode_prefixed(&built.encoded_command),
            digest: hex_encode_prefixed(&built.digest),
            expires_at: format_unix_rfc3339(exp_unix),
        })
    }

    async fn observe(&self, tx: ChainTransaction) -> Result<Vec<RailFact>, DomainError> {
        self.observe_live(&tx)
            .await
            .map_err(|_| DomainError::Unavailable)
    }
}

struct SepoliaCredit {
    recv: ItsDestinationReceivedEvent,
    token: [u8; 20],
    height: u64,
    block_hash: String,
}

fn hex_u64(s: &str) -> Result<u64, String> {
    u64::from_str_radix(s.trim_start_matches("0x"), 16).map_err(|e| e.to_string())
}

#[cfg(test)]
fn hex_body(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn hex_bytes(raw: &str) -> Option<Vec<u8>> {
    let h = raw.trim().strip_prefix("0x").unwrap_or(raw.trim());
    if !h.len().is_multiple_of(2) {
        return None;
    }
    (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).ok())
        .collect()
}

/// Offset or length in the ABI word at `at`.
fn abi_usize(raw: &[u8], at: usize) -> Option<usize> {
    let w = raw.get(at..at.checked_add(32)?)?;
    if w[..24] != [0u8; 24] {
        return None;
    }
    usize::try_from(u64::from_be_bytes(w[24..].try_into().ok()?)).ok()
}

/// Dynamic `string`/`bytes` whose offset is the head word at `head`.
fn abi_bytes(raw: &[u8], head: usize) -> Option<&[u8]> {
    let at = abi_usize(raw, head)?;
    let start = at.checked_add(32)?;
    raw.get(start..start.checked_add(abi_usize(raw, at)?)?)
}

/// Stellar ITS publishes `SendToHub(3, destinationChain, transfer)`; return the Sepolia transfer.
fn unwrap_send_to_hub(raw: Vec<u8>) -> Option<Vec<u8>> {
    if abi_usize(&raw, 0)? != 3 {
        return Some(raw);
    }
    if abi_bytes(&raw, 32)? != AXELAR_SEPOLIA_CHAIN.as_bytes() {
        return None;
    }
    abi_bytes(&raw, 64).map(<[u8]>::to_vec)
}

/// ITS hub transfer payload as published by Axelarscan (`call.returnValues.payload`, hex).
fn extract_hub_payload(body: &str) -> Option<Vec<u8>> {
    let val: Value = serde_json::from_str(body).ok()?;
    let entry = val
        .get("data")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .unwrap_or(&val);
    unwrap_send_to_hub(hex_bytes(
        entry.pointer("/call/returnValues/payload")?.as_str()?,
    )?)
}

struct ParsedAxelarItsFields {
    token_id: String,
    recipient: String,
    amount: String,
    executed_chain: Option<String>,
    executed_tx_hash: Option<String>,
}

fn parse_axelar_its_fields(body: &str) -> Result<ParsedAxelarItsFields, String> {
    let val: Value =
        serde_json::from_str(body).map_err(|e| format!("invalid Axelar GMP JSON: {e}"))?;
    let entry = val
        .get("data")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .unwrap_or(&val);
    let its_obj = entry.get("interchain_transfer").unwrap_or(entry);
    let token_id_raw = its_obj
        .get("tokenId")
        .or_else(|| entry.get("tokenId"))
        .and_then(Value::as_str)
        .ok_or_else(|| "missing tokenId in Axelar GMP payload".to_owned())?;
    let token_id_norm = if token_id_raw.trim().starts_with("0x") {
        token_id_raw.trim().to_owned()
    } else {
        format!("0x{}", token_id_raw.trim())
    };
    let parsed_tid =
        parse_hex32(&token_id_norm).map_err(|e| format!("invalid Axelar tokenId: {e}"))?;
    if parsed_tid == [0u8; 32] {
        return Err("Axelar tokenId must not be zero".to_owned());
    }
    let token_id = hex_encode_prefixed(&parsed_tid);
    let recipient_raw = its_obj
        .get("destinationAddress")
        .or_else(|| its_obj.get("rawDestinationAddress"))
        .or_else(|| entry.get("recipient"))
        .and_then(Value::as_str)
        .ok_or_else(|| "missing recipient in Axelar GMP payload".to_owned())?;
    let recipient = decode_axelar_evm_recipient(recipient_raw)?;
    let amount_val = its_obj
        .get("amount")
        .or_else(|| entry.get("amount"))
        .ok_or_else(|| "missing amount in Axelar GMP payload".to_owned())?;
    let amount = if let Some(s) = amount_val.as_str() {
        s.trim().to_owned()
    } else if let Some(u) = amount_val.as_u64() {
        u.to_string()
    } else {
        return Err("unsupported Axelar amount type".to_owned());
    };
    let parsed_amt =
        parse_canonical_amount(&amount).map_err(|e| format!("invalid Axelar amount: {e:?}"))?;
    if parsed_amt <= 0 {
        return Err("Axelar amount must be positive".to_owned());
    }
    let executed_chain = entry
        .pointer("/executed/chain")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let executed_tx = entry
        .pointer("/executed/transactionHash")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    Ok(ParsedAxelarItsFields {
        token_id,
        recipient,
        amount,
        executed_chain,
        executed_tx_hash: executed_tx,
    })
}

/// Non-empty string at `pointer` in the first search result.
fn first_entry_str(body: &str, pointer: &str) -> Option<String> {
    let val: Value = serde_json::from_str(body).ok()?;
    let entry = val
        .get("data")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .unwrap_or(&val);
    entry
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn decode_axelar_evm_recipient(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if parse_evm_address(trimmed).is_ok() {
        return Ok(trimmed.to_ascii_lowercase());
    }
    // Axelarscan Stellar indexer returns `"0x<base64(20 bytes)>"` in interchain_transfer.destinationAddress.
    let maybe_b64 = trimmed.strip_prefix("0x").unwrap_or(trimmed);
    if let Ok(bytes) = b64_decode(maybe_b64) {
        if bytes.len() == 20 {
            let hex = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
            let prefixed = format!("0x{hex}");
            let _ = parse_evm_address(&prefixed)
                .map_err(|e| format!("invalid decoded Axelar recipient: {e:?}"))?;
            return Ok(prefixed);
        }
    }
    Err("invalid Axelar recipient format".to_owned())
}

fn b64_decode(input: &str) -> Result<Vec<u8>, String> {
    let cleaned = input.trim();
    if !cleaned.len().is_multiple_of(4) {
        return Err("invalid base64 length".to_owned());
    }
    let val_of = |c: u8| -> Result<u32, String> {
        match c {
            b'A'..=b'Z' => Ok((c - b'A') as u32),
            b'a'..=b'z' => Ok((c - b'a' + 26) as u32),
            b'0'..=b'9' => Ok((c - b'0' + 52) as u32),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err("invalid base64 char".to_owned()),
        }
    };
    let bytes = cleaned.as_bytes();
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for chunk in bytes.as_chunks::<4>().0 {
        let a = val_of(chunk[0])?;
        let b = val_of(chunk[1])?;
        let c = if chunk[2] == b'=' {
            0
        } else {
            val_of(chunk[2])?
        };
        let d = if chunk[3] == b'=' {
            0
        } else {
            val_of(chunk[3])?
        };
        let n = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((n >> 16) & 0xff) as u8);
        if chunk[2] != b'=' {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if chunk[3] != b'=' {
            out.push((n & 0xff) as u8);
        }
    }
    Ok(out)
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn format_now_rfc3339() -> String {
    format_unix_rfc3339(now_unix_secs())
}

fn format_unix_rfc3339(secs: u64) -> String {
    let days = secs / 86_400;
    let sod = secs % 86_400;
    let hh = sod / 3_600;
    let mm = (sod % 3_600) / 60;
    let ss = sod % 60;
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

fn derive_uuid_from_parts(domain: &str, parts: &[&[u8]], now: u64) -> String {
    let mut buf = Vec::new();
    buf.extend_from_slice(domain.as_bytes());
    buf.push(0);
    for p in parts {
        buf.extend_from_slice(&(p.len() as u32).to_be_bytes());
        buf.extend_from_slice(p);
    }
    buf.extend_from_slice(&now.to_be_bytes());
    let digest = sha256(&buf);
    let mut b = [0u8; 16];
    b.copy_from_slice(&digest[..16]);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbitra_rail_common::Outcome;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn live_its_rail_observes_axelar_gmp_over_http() {
        let body = "{\"sourceChain\":\"stellar-2026-q1-2\",\"destinationChain\":\"ethereum-sepolia\",\"messageId\":\"0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-6\",\"status\":\"source_gateway_called\",\"payloadHash\":\"0x2222222222222222222222222222222222222222222222222222222222222222\",\"tokenId\":\"0x7777777777777777777777777777777777777777777777777777777777777777\",\"recipient\":\"0xabcdefabcdefabcdefabcdefabcdefabcdefabcd\",\"amount\":\"250000\"}";
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        });

        let rpc_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let rpc_addr = rpc_listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = rpc_listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let body = r#"{"jsonrpc":"2.0","id":1,"result":{"status":"0x1"}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        });

        let rail = LiveItsRail::new(AxelarRpcConfig {
            axelarscan_base_url: format!("http://{addr}"),
            sepolia_rpc_url: format!("http://{rpc_addr}"),
            retry_delays: vec![Duration::from_millis(5)],
            ..AxelarRpcConfig::default()
        })
        .unwrap();

        let facts = rail
            .observe(ChainTransaction {
                id: "00000000-0000-4000-8000-000000000010".to_owned(),
                org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
                network: NetworkId::StellarTestnet,
                tx_hash: "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                    .to_owned(),
                height: "6286384".to_owned(),
                block_hash: "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
                    .to_owned(),
                result: Outcome::Confirmed,
                fee_asset: "stellar:testnet/native/XLM".to_owned(),
                fee: "1000".to_owned(),
                observed_at: "2026-12-17T00:00:00Z".to_owned(),
            })
            .await
            .expect("live its observe");
        assert!(facts.len() >= 2);
    }

    #[tokio::test]
    async fn live_its_rail_quotes_via_api_and_fails_closed_when_unconfigured() {
        let quote_req = QuoteRequest {
            treasury_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            account_id: "00000000-0000-4000-8000-000000000002".to_owned(),
            route: RouteId::ItsStellarSepoliaOrbaxV1,
            asset: ORBAX_RUNTIME_ASSET_ID.to_owned(),
            gross: "1000000".to_owned(),
            beneficiary: "0xabcdefabcdefabcdefabcdefabcdefabcdefabcd".to_owned(),
            action: Action::Transfer,
        };
        let unconfigured = LiveItsRail::new(AxelarRpcConfig::default()).unwrap();
        assert_eq!(
            unconfigured.quote(quote_req.clone()).await,
            Err(DomainError::Unavailable)
        );

        let fee_body = "{\"totalFee\":\"180000\"}";
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            fee_body.len(),
            fee_body
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        });

        let configured = LiveItsRail::new(AxelarRpcConfig {
            axelarscan_base_url: format!("http://{addr}"),
            its_gateway: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".to_owned(),
            token_id: [0x77; 32],
            retry_delays: vec![Duration::from_millis(5)],
            ..AxelarRpcConfig::default()
        })
        .unwrap();
        let q = configured.quote(quote_req).await.expect("live its quote");
        assert_ne!(q.id, "00000000-0000-4000-8000-000000000001");
        assert_ne!(q.expires_at, "2026-12-18T12:02:00Z");
    }

    #[tokio::test]
    async fn live_its_rail_decodes_real_axelarscan_search_gmp_and_scalar_fee() {
        // Real Axelarscan scalar fee response (e.g. 836837) and searchGMP search shape
        let fee_body = "836837";
        let fee_resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            fee_body.len(),
            fee_body
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let fee_addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let _ = sock.write_all(fee_resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        });
        let configured = LiveItsRail::new(AxelarRpcConfig {
            axelarscan_base_url: format!("http://{fee_addr}"),
            its_gateway: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".to_owned(),
            token_id: [0x77; 32],
            retry_delays: vec![Duration::from_millis(5)],
            ..AxelarRpcConfig::default()
        })
        .unwrap();
        assert_eq!(
            configured.fetch_its_native_fee(1_000_000).await.unwrap(),
            836_837
        );

        let token_id_hex = "77".repeat(32);
        let search_body = format!(
            r#"{{"data":[{{"id":"0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-1","status":"executed","call":{{"chain":"stellar-2026-q1-2","returnValues":{{"destinationChain":"axelar"}}}},"interchain_transfer":{{"tokenId":"{token_id_hex}","destinationAddress":"0xeckUUzV32rcD4Xwfx045ZDc9NQ0=","destinationChain":"ethereum-sepolia","amount":"1000000"}},"executed":{{"chain":"ethereum-sepolia","transactionHash":"0xexecutedsepoliatx"}}}}]}}"#
        );
        let search_resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            search_body.len(),
            search_body
        );
        let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let search_addr = listener2.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener2.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let _ = sock.write_all(search_resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        });
        let rpc_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let rpc_addr = rpc_listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = rpc_listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let body = r#"{"jsonrpc":"2.0","id":1,"result":{"status":"0x1"}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        });
        let rail = LiveItsRail::new(AxelarRpcConfig {
            axelarscan_base_url: format!("http://{search_addr}"),
            sepolia_rpc_url: format!("http://{rpc_addr}"),
            retry_delays: vec![Duration::from_millis(5)],
            ..AxelarRpcConfig::default()
        })
        .unwrap();
        let facts = rail
            .observe(ChainTransaction {
                id: "00000000-0000-4000-8000-000000000012".to_owned(),
                org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
                network: NetworkId::StellarTestnet,
                tx_hash: "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                    .to_owned(),
                height: "6286384".to_owned(),
                block_hash: "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
                    .to_owned(),
                result: Outcome::Confirmed,
                fee_asset: "stellar:testnet/native/XLM".to_owned(),
                fee: "836837".to_owned(),
                observed_at: "2026-12-18T12:00:00Z".to_owned(),
            })
            .await
            .expect("real searchGMP observe");
        // executed + a status-only successful Sepolia receipt is not destination proof.
        assert!(!facts.iter().any(|f| matches!(f, RailFact::Credit(_))));
    }

    #[tokio::test]
    async fn live_its_rail_follows_two_hop_hub_child_message_id() {
        let hop1_tid = "66".repeat(32);
        let hop1_body = format!(
            r#"{{"data":[{{"id":"0xa1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8-6","status":"executed","call":{{"chain":"stellar-2026-q1-2","returnValues":{{"destinationChain":"axelar"}}}},"interchain_transfer":{{"tokenId":"{hop1_tid}","destinationAddress":"0xVxRBf9SQGYo4cESn3L5j1lZisFs=","destinationChain":"ethereum-sepolia","amount":"1000000"}},"executed":{{"chain":"axelar","transactionHash":"0xhop1axelar","childMessageIDs":["0xhop1axelar-341372336"]}}}}]}}"#
        );
        let hop2_called_body = r#"{"data":[{"id":"0xhop1axelar-341372336","status":"called","call":{"chain":"axelar","returnValues":{"destinationChain":"ethereum-sepolia","messageId":"0xhop1axelar-341372336"}}}]}"#;
        let hop2_executed_body = r#"{"data":[{"id":"0xhop1axelar-341372336","status":"executed","call":{"chain":"axelar","returnValues":{"destinationChain":"ethereum-sepolia","messageId":"0xhop1axelar-341372336"}},"executed":{"chain":"ethereum-sepolia","transactionHash":"0xsepoliaminttx"}}]}"#;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hop1_clone = hop1_body.to_owned();
        let hop2_pending_clone = hop2_called_body.to_owned();
        let hop2_done_clone = hop2_executed_body.to_owned();

        tokio::spawn(async move {
            let mut hop2_calls = 0usize;
            for _ in 0..4 {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = if req.contains("0xhop1axelar-341372336") {
                    hop2_calls += 1;
                    if hop2_calls == 1 {
                        &hop2_pending_clone
                    } else {
                        &hop2_done_clone
                    }
                } else {
                    &hop1_clone
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        });

        let rpc_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let rpc_addr = rpc_listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = rpc_listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let body = r#"{"jsonrpc":"2.0","id":1,"result":{"status":"0x1"}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        });

        let rail = LiveItsRail::new(AxelarRpcConfig {
            axelarscan_base_url: format!("http://{addr}"),
            sepolia_rpc_url: format!("http://{rpc_addr}"),
            retry_delays: vec![Duration::from_millis(5)],
            ..AxelarRpcConfig::default()
        })
        .unwrap();
        let tx = ChainTransaction {
            id: "00000000-0000-4000-8000-000000000013".to_owned(),
            org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            network: NetworkId::StellarTestnet,
            tx_hash: "a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8".to_owned(),
            height: "6286384".to_owned(),
            block_hash: "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
                .to_owned(),
            result: Outcome::Confirmed,
            fee_asset: "stellar:testnet/native/XLM".to_owned(),
            fee: "3000000".to_owned(),
            observed_at: "2026-12-18T12:00:00Z".to_owned(),
        };

        let pending_facts = rail
            .observe(tx.clone())
            .await
            .expect("hop2 pending observe");
        assert!(
            !pending_facts
                .iter()
                .any(|f| matches!(f, RailFact::Credit(_))),
            "hop 2 in called state must not emit destination Credit yet"
        );

        let done_facts = rail.observe(tx).await.expect("hop2 executed observe");
        assert!(
            !done_facts.iter().any(|f| matches!(f, RailFact::Credit(_))),
            "hop 2 executed without chain-derived destination proof must not emit Credit"
        );
    }

    async fn serve(h: impl Fn(&str) -> String + Send + 'static) -> String {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                loop {
                    let n = s.read(&mut chunk).await.unwrap_or(0);
                    buf.extend_from_slice(&chunk[..n]);
                    let txt = String::from_utf8_lossy(&buf).to_string();
                    if let Some(i) = txt.find("\r\n\r\n") {
                        let cl = txt[..i]
                            .to_ascii_lowercase()
                            .split("content-length:")
                            .nth(1)
                            .and_then(|r| {
                                r.lines()
                                    .next()
                                    .and_then(|v| v.trim().parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        if buf.len() >= i + 4 + cl || n == 0 {
                            break;
                        }
                    } else if n == 0 {
                        break;
                    }
                }
                let body = h(&String::from_utf8_lossy(&buf));
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(resp.as_bytes()).await;
                let _ = s.shutdown().await;
            }
        });
        format!("http://{addr}")
    }

    const MSG: &str = "0xaaaa-1";
    const DEST: [u8; 20] = [0xCD; 20];
    const TOKEN: [u8; 20] = [0x33; 20];
    const AMOUNT: i128 = 1_000_000;
    const EPOCH: [u8; 32] = [0x09; 32];

    fn cmd_id() -> [u8; 32] {
        compute_command_id(AXELAR_STELLAR_CHAIN, MSG)
    }

    fn report(token: [u8; 20]) -> ManagerVerificationReport {
        ManagerVerificationReport {
            token_id: [0x77; 32],
            salt: crate::command::checked_derive_its_salt(&EPOCH).unwrap(),
            stellar_token: [1; 32],
            stellar_manager: [2; 32],
            sepolia_token: token,
            sepolia_manager: [4; 20],
        }
    }

    fn search_body(with_payload: bool) -> String {
        let payload = crate::command::encode_its_hub_transfer_payload(
            &[0x77; 32],
            b"stellar-src",
            &DEST,
            AMOUNT,
            &[],
        )
        .unwrap();
        let p = if with_payload {
            format!(
                ",\"returnValues\":{{\"payload\":\"0x{}\"}}",
                hex_body(&payload)
            )
        } else {
            String::new()
        };
        format!(
            r#"{{"data":[{{"id":"{MSG}","status":"executed","payloadHash":"0x{}","call":{{"chain":"stellar-2026-q1-2"{p}}},"interchain_transfer":{{"tokenId":"{}","destinationAddress":"0x{}","destinationChain":"ethereum-sepolia","amount":"{AMOUNT}"}},"executed":{{"chain":"ethereum-sepolia","transactionHash":"0xdd"}}}}]}}"#,
            "22".repeat(32),
            "77".repeat(32),
            hex_body(&DEST)
        )
    }

    fn word(v: u128) -> String {
        format!("{v:064x}")
    }

    fn abi_string(v: &[u8]) -> String {
        let mut padded = v.to_vec();
        padded.resize(v.len().div_ceil(32) * 32, 0);
        format!("{}{}", word(v.len() as u128), hex_body(&padded))
    }

    fn receipt(its_amount: i128, mint_emitter: [u8; 20], with_logs: bool) -> String {
        receipt_with(its_amount, &[mint_emitter], with_logs)
    }

    /// One `Transfer(0x0, DEST, its_amount)` per emitter in `mints`.
    fn receipt_with(its_amount: i128, mints: &[[u8; 20]], with_logs: bool) -> String {
        let dest32 = format!("0x{}{}", "00".repeat(12), hex_body(&DEST));
        let its = format!(
            r#"{{"address":"{}","topics":["{}","{}","0x{}","{dest32}"],"data":"0x{}{}{}{}{}{}"}}"#,
            hex_encode_prefixed(&frozen_sepolia_its().unwrap()),
            hex_encode_prefixed(&keccak256(
                b"InterchainTransferReceived(bytes32,bytes32,string,bytes,address,uint256,bytes32)"
            )),
            hex_encode_prefixed(&cmd_id()),
            "77".repeat(32),
            word(128),
            word(192),
            word(its_amount as u128),
            word(0),
            abi_string(AXELAR_STELLAR_CHAIN.as_bytes()),
            abi_string(b"stellar-src")
        );
        let mint: String = mints
            .iter()
            .map(|emitter| {
                format!(
                    r#",{{"address":"{}","topics":["{}","0x{}","{dest32}"],"data":"0x{}"}}"#,
                    hex_encode_prefixed(emitter),
                    hex_encode_prefixed(&keccak256(b"Transfer(address,address,uint256)")),
                    "00".repeat(32),
                    word(its_amount as u128)
                )
            })
            .collect();
        let logs = if with_logs {
            format!("{its}{mint}")
        } else {
            String::new()
        };
        format!(
            r#"{{"jsonrpc":"2.0","id":1,"result":{{"status":"0x1","blockNumber":"0x10","blockHash":"0x{}","logs":[{logs}]}}}}"#,
            "ee".repeat(32)
        )
    }

    /// Finalized head 0x20 and the receipt block canonical.
    fn eth_mock(rcpt: String) -> impl Fn(&str) -> String + Send + 'static {
        eth_mock_at(rcpt, 0x20, "ee")
    }

    fn eth_mock_at(
        rcpt: String,
        finalized: u64,
        canonical: &'static str,
    ) -> impl Fn(&str) -> String + Send + 'static {
        move |req| {
            if req.contains("eth_getTransactionReceipt") {
                rcpt.clone()
            } else if req.contains("eth_getBlockByNumber") {
                let (n, h) = if req.contains("finalized") {
                    (finalized, "aa")
                } else {
                    (0x10, canonical)
                };
                format!(
                    r#"{{"jsonrpc":"2.0","id":1,"result":{{"number":"0x{n:x}","hash":"0x{}"}}}}"#,
                    h.repeat(32)
                )
            } else {
                // Balances: a second transfer of 777 reached the same beneficiary in this block.
                let v = if req.contains("blockHash") {
                    7 + AMOUNT + 777
                } else {
                    7
                };
                format!(r#"{{"jsonrpc":"2.0","id":1,"result":"0x{v:064x}"}}"#)
            }
        }
    }

    async fn observe_executed(
        search: String,
        rpc: Option<impl Fn(&str) -> String + Send + 'static>,
        registration: Option<ManagerVerificationReport>,
    ) -> Vec<RailFact> {
        let base = serve(move |_| search.clone()).await;
        let sepolia_rpc_url = match rpc {
            Some(h) => serve(h).await,
            None => String::new(),
        };
        let rail = LiveItsRail::new(AxelarRpcConfig {
            axelarscan_base_url: base,
            sepolia_rpc_url,
            registration,
            epoch: EPOCH,
            retry_delays: vec![Duration::from_millis(5)],
            ..AxelarRpcConfig::default()
        })
        .unwrap();
        rail.observe(ChainTransaction {
            id: "00000000-0000-4000-8000-000000000014".to_owned(),
            org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            network: NetworkId::StellarTestnet,
            tx_hash: "0xaaaa".to_owned(),
            height: "6286384".to_owned(),
            block_hash: "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
                .to_owned(),
            result: Outcome::Confirmed,
            fee_asset: "stellar:testnet/native/XLM".to_owned(),
            fee: "836837".to_owned(),
            observed_at: "2026-12-18T12:00:00Z".to_owned(),
        })
        .await
        .expect("observe")
    }

    fn has_credit(f: &[RailFact]) -> bool {
        f.iter().any(|x| matches!(x, RailFact::Credit(_)))
    }

    #[tokio::test]
    async fn executed_with_chain_proven_registered_mint_completes() {
        let rpc = eth_mock(receipt(AMOUNT, TOKEN, true));
        let f = observe_executed(search_body(true), Some(rpc), Some(report(TOKEN))).await;
        assert!(has_credit(&f), "{f:?}");
        assert!(f.iter().any(|x| matches!(x, RailFact::Source(t)
            if t.network == NetworkId::Eip15511155111 && t.height == "16")));
    }

    /// Live testnet shape: a `SendToHub` wrapper, then a child hub message with its own command id.
    #[tokio::test]
    async fn hub_wrapped_two_hop_transfer_completes_with_child_command_id() {
        let plain = search_body(true);
        let inner = plain.split("\"payload\":\"0x").nth(1).unwrap();
        let inner = &inner[..inner.find('"').unwrap()];
        let wrapped = format!(
            "{}{}{}{}{}{}",
            word(3),
            word(96),
            word(160),
            abi_string(AXELAR_SEPOLIA_CHAIN.as_bytes()),
            word((inner.len() / 2) as u128),
            inner
        );
        let parent = plain.replace(inner, &wrapped).replace(
            r#""chain":"ethereum-sepolia","transactionHash":"0xdd""#,
            r#""chain":"axelar","childMessageIDs":["child-1"]"#,
        );
        let child_cmd = format!("0x{}", "ac".repeat(32));
        let child = r#"{"data":[{"id":"child-1","status":"executed","approved":{"returnValues":{"commandId":"CMD"}},"call":{"chain":"axelar","parentMessageID":"PARENT","returnValues":{"destinationChain":"ethereum-sepolia","messageId":"child-1"}},"executed":{"chain":"ethereum-sepolia","transactionHash":"0xdd"}}]}"#;
        let child = child.replace("CMD", &child_cmd).replace("PARENT", MSG);
        // Axelarscan answering with a child of some other transfer proves nothing.
        let stray = child.replace(MSG, "0xbbbb-1");
        let ours =
            receipt(AMOUNT, TOKEN, true).replace(&hex_encode_prefixed(&cmd_id()), &child_cmd);
        let foreign = ours.replace(&hex_body(b"stellar-src"), &hex_body(b"stellar-bad"));
        for (rcpt, child, credited) in [
            (ours.clone(), child.clone(), true),
            (foreign, child.clone(), false),
            (ours, stray, false),
        ] {
            let parent = parent.clone();
            let search = move |req: &str| {
                if req.contains(r#""messageId":"child-1""#) {
                    child.clone()
                } else {
                    parent.clone()
                }
            };
            let rail = LiveItsRail::new(AxelarRpcConfig {
                axelarscan_base_url: serve(search).await,
                sepolia_rpc_url: serve(eth_mock(rcpt)).await,
                registration: Some(report(TOKEN)),
                epoch: EPOCH,
                retry_delays: vec![Duration::from_millis(5)],
                ..AxelarRpcConfig::default()
            })
            .unwrap();
            let f = rail
                .observe(ChainTransaction {
                    id: "00000000-0000-4000-8000-000000000015".to_owned(),
                    org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
                    network: NetworkId::StellarTestnet,
                    tx_hash: "0xaaaa".to_owned(),
                    height: "6286384".to_owned(),
                    block_hash: format!("0x{}", "bb".repeat(32)),
                    result: Outcome::Confirmed,
                    fee_asset: "stellar:testnet/native/XLM".to_owned(),
                    fee: "836837".to_owned(),
                    observed_at: "2026-12-18T12:00:00Z".to_owned(),
                })
                .await
                .expect("observe");
            assert_eq!(has_credit(&f), credited, "{f:?}");
            // The receipt is keyed on the destination command, so it cannot pay a second intent.
            for x in &f {
                if let RailFact::Credit(r) = x {
                    assert_eq!(r.id, format!("axl-rcpt-{child_cmd}"));
                }
            }
        }
    }

    #[tokio::test]
    async fn record_of_another_source_transaction_is_rejected() {
        let other = search_body(true).replace(MSG, "0xbbbb-1");
        let rail = LiveItsRail::new(AxelarRpcConfig {
            axelarscan_base_url: serve(move |_| other.clone()).await,
            ..AxelarRpcConfig::default()
        })
        .unwrap();
        let tx = ChainTransaction {
            id: "00000000-0000-4000-8000-000000000016".to_owned(),
            org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            network: NetworkId::StellarTestnet,
            tx_hash: "0xaaaa".to_owned(),
            height: "1".to_owned(),
            block_hash: format!("0x{}", "bb".repeat(32)),
            result: Outcome::Confirmed,
            fee_asset: "stellar:testnet/native/XLM".to_owned(),
            fee: "1".to_owned(),
            observed_at: "2026-12-18T12:00:00Z".to_owned(),
        };
        let err = rail.observe_live(&tx).await.unwrap_err();
        assert!(err.contains("another source transaction"), "{err}");
    }

    #[tokio::test]
    async fn unfinalized_or_reorged_receipt_stays_pending() {
        for (head, canonical) in [(0x0f, "ee"), (0x20, "dd")] {
            let rpc = eth_mock_at(receipt(AMOUNT, TOKEN, true), head, canonical);
            let f = observe_executed(search_body(true), Some(rpc), Some(report(TOKEN))).await;
            assert!(!has_credit(&f), "{head} {canonical}");
            assert!(!f.iter().any(|x| matches!(x, RailFact::Dispute(_))));
        }
    }

    #[tokio::test]
    async fn exploit_executed_plus_unrelated_successful_tx_never_completes() {
        let unrelated = receipt(AMOUNT, TOKEN, false);
        let f = observe_executed(
            search_body(true),
            Some(eth_mock(unrelated)),
            Some(report(TOKEN)),
        )
        .await;
        assert!(!has_credit(&f));
        let bare = r#"{"jsonrpc":"2.0","id":1,"result":{"status":"0x1"}}"#.to_owned();
        let f =
            observe_executed(search_body(true), Some(eth_mock(bare)), Some(report(TOKEN))).await;
        assert!(!has_credit(&f));
    }

    #[tokio::test]
    async fn missing_binding_payload_or_rpc_is_unknown_not_complete() {
        let ok = || eth_mock(receipt(AMOUNT, TOKEN, true));
        assert!(!has_credit(
            &observe_executed(search_body(true), Some(ok()), None).await
        ));
        assert!(!has_credit(
            &observe_executed(search_body(false), Some(ok()), Some(report(TOKEN))).await
        ));
        assert!(!has_credit(
            &observe_executed(
                search_body(true),
                None::<fn(&str) -> String>,
                Some(report(TOKEN))
            )
            .await
        ));
    }

    #[tokio::test]
    async fn missing_foreign_or_duplicate_token_transfer_is_unknown() {
        for mints in [vec![], vec![[0x99; 20]], vec![TOKEN, TOKEN]] {
            let rpc = eth_mock(receipt_with(AMOUNT, &mints, true));
            let f = observe_executed(search_body(true), Some(rpc), Some(report(TOKEN))).await;
            assert!(!has_credit(&f), "{mints:?}");
            assert!(!f.iter().any(|x| matches!(x, RailFact::Dispute(_))));
        }
        // The chain itself credited another amount than was sent: refuted, not unknown.
        let rpc = eth_mock(receipt(AMOUNT - 1, TOKEN, true));
        let f = observe_executed(search_body(true), Some(rpc), Some(report(TOKEN))).await;
        assert!(!has_credit(&f));
        assert!(f.iter().any(|x| matches!(x, RailFact::Dispute(_))));
    }
}
