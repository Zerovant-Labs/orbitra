use crate::observe::{
    observe_oft_strict, parse_lz_scan_fixture_json, LzDeliveryStatus, LzDestinationReceiveEvent,
    LzFinalEvidence, LzObservationContext, LzSourceSendEvent,
};
use crate::packet::{
    bytes32_to_evm_address, compute_guid, decode_stellar_strkey, encode_oft_packet,
    evm_address_to_bytes32, hex_encode_prefixed, keccak256, parse_evm_address, parse_hex32, sha256,
    validate_orblz_request, OftRouteConfig, StellarAddressKind, ValidatedOftWiring,
    ORBLZ_DESTINATION_ASSET_ID, ORBLZ_SOURCE_ASSET_ID, SEPOLIA_EID, SEPOLIA_ENDPOINT,
    STELLAR_TESTNET_EID,
};
use crate::{OftQuoteFixtureParams, OftRail};
use orbitra_rail_common::{
    evm_block_finalized, insert_destination_tx, Action, BoundIntent, ChainTransaction, DomainError,
    EvidenceLevel, NetworkId, Phase, Prepared, Quote, QuoteRequest, RailFact, RailV1,
    RouteCapability, RouteId,
};
use serde_json::{json, Value};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DEFAULT_LZ_SCAN_SANDBOX_URL: &str = "https://scan-testnet.layerzero-api.com";
pub const DEFAULT_SOROBAN_TESTNET_RPC: &str = "https://soroban-testnet.stellar.org";
pub const DEFAULT_HTTP_TIMEOUT_SECS: u64 = 10;

#[derive(Clone, Debug)]
pub struct LayerZeroRpcConfig {
    pub lz_scan_base_url: String,
    pub soroban_rpc_url: String,
    pub sepolia_rpc_url: String,
    /// Registered Sepolia ORBLZ OFT (token + peer); destination logs must come from this address.
    pub sepolia_oft: String,
    pub timeout: Duration,
    pub retry_delays: Vec<Duration>,
    pub oft_contract: String,
    pub stellar_endpoint: String,
    pub dst_eid: u32,
    pub org_id: String,
    pub policy_native_cap: i128,
}

impl Default for LayerZeroRpcConfig {
    fn default() -> Self {
        Self {
            lz_scan_base_url: DEFAULT_LZ_SCAN_SANDBOX_URL.to_owned(),
            soroban_rpc_url: DEFAULT_SOROBAN_TESTNET_RPC.to_owned(),
            sepolia_rpc_url: String::new(),
            sepolia_oft: String::new(),
            timeout: Duration::from_secs(DEFAULT_HTTP_TIMEOUT_SECS),
            retry_delays: vec![
                Duration::from_secs(2),
                Duration::from_secs(4),
                Duration::from_secs(8),
                Duration::from_secs(16),
                Duration::from_secs(30),
            ],
            oft_contract: String::new(),
            stellar_endpoint: String::new(),
            dst_eid: 0,
            org_id: String::new(),
            policy_native_cap: 5_000_000,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LiveOftRail {
    cfg: LayerZeroRpcConfig,
    http: reqwest::Client,
}

impl LiveOftRail {
    pub fn new(cfg: LayerZeroRpcConfig) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .timeout(cfg.timeout)
            .user_agent("orbitra-rail-layerzero/0.1.0")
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

    pub async fn check_lz_scan_health(&self) -> Result<bool, String> {
        let base = self.cfg.lz_scan_base_url.trim_end_matches('/');
        let url = format!("{base}/v1/messages/tx/0x0000000000000000000000000000000000000000000000000000000000000000");
        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("lz scan probe: {e}"))?;
        let code = resp.status().as_u16();
        Ok(resp.status().is_success() || code == 404)
    }

    pub async fn observe_live(&self, tx: &ChainTransaction) -> Result<Vec<RailFact>, String> {
        let base = self.cfg.lz_scan_base_url.trim_end_matches('/');
        // LayerZero Scan 404s a Stellar source hash that carries `0x`.
        let hash = tx.tx_hash.trim_start_matches("0x");
        let url = format!("{base}/v1/messages/tx/{hash}");
        let body = self.send_with_retry(|| self.http.get(&url).send()).await?;
        let mut scan = parse_lz_scan_fixture_json(&body).map_err(|e| e.to_string())?;
        validate_orblz_request(
            scan.src_eid,
            scan.dst_eid,
            ORBLZ_SOURCE_ASSET_ID,
            "TRANSFER",
        )
        .map_err(|e| e.to_string())?;
        let same_source = scan
            .src_tx_hash
            .as_deref()
            .map(|h| h.trim_start_matches("0x").eq_ignore_ascii_case(hash));
        if same_source == Some(false) {
            return Err("LZ Scan answered for another source transaction".to_owned());
        }
        let (recipient, amount_sd) = parse_lz_scan_oft_fields(&body)?;
        let payload_hash = scan
            .payload_hash
            .clone()
            .unwrap_or_else(|| tx.block_hash.clone());
        let send = LzSourceSendEvent {
            guid: scan.guid.clone(),
            src_eid: STELLAR_TESTNET_EID,
            dst_eid: SEPOLIA_EID,
            tx_hash: tx.tx_hash.clone(),
            height: tx.height.clone(),
            block_hash: tx.block_hash.clone(),
            payload_hash,
            recipient,
            amount_sd,
            fee: tx.fee.clone(),
            observed_at: tx.observed_at.clone(),
        };
        // Destination evidence comes only from Sepolia chain reads, never from the request or the scan.
        let wiring = self.wiring().ok();
        let credit = if scan.status == LzDeliveryStatus::Delivered
            && wiring.is_some()
            && same_source == Some(true)
        {
            match (scan.dst_tx_hash.as_deref(), scan.payload_hash.is_some()) {
                (Some(dst_tx), true) if !dst_tx.trim().is_empty() => self
                    .read_sepolia_credit(&scan.guid, dst_tx, &tx.observed_at)
                    .await
                    .ok(),
                _ => None,
            }
        } else {
            None
        };
        if scan.status == LzDeliveryStatus::Delivered && credit.is_none() {
            // Missing destination evidence is UNKNOWN: keep it pending, never Completed.
            scan.status = LzDeliveryStatus::Confirming;
        }
        let ctx = LzObservationContext {
            org_id: tx.org_id.clone(),
            treasury_id: tx.org_id.clone(),
            intent_id: tx.id.clone(),
            observed_at: tx.observed_at.clone(),
        };
        let ev = credit
            .as_ref()
            .zip(wiring.as_ref())
            .map(|(c, w)| LzFinalEvidence {
                packet: &c.packet,
                wiring: w,
                asset: ORBLZ_DESTINATION_ASSET_ID,
                transfer_amount: &c.transferred,
            });
        observe_oft_strict(
            &ctx,
            &send,
            &scan,
            credit.as_ref().map(|c| &c.recv),
            ev.as_ref(),
        )
        .map(|r| {
            let mut facts = r.facts;
            if let Some(c) = &credit {
                insert_destination_tx(&mut facts, tx, &c.recv.tx_hash, c.height, &c.block_hash);
            }
            facts
        })
        .map_err(|e| e.to_string())
    }

    fn wiring(&self) -> Result<ValidatedOftWiring, String> {
        OftRouteConfig::default_frozen_for_peers(&self.cfg.oft_contract, &self.cfg.sepolia_oft)
            .validate()
            .map_err(|e| format!("oft wiring: {e}"))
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

    /// Derive the destination credit from the logs of a finalized Sepolia receipt. Any gap or
    /// ambiguity is an Err (UNKNOWN).
    async fn read_sepolia_credit(
        &self,
        guid_hex: &str,
        dst_tx: &str,
        observed_at: &str,
    ) -> Result<SepoliaCredit, String> {
        let oft = parse_evm_address(self.cfg.sepolia_oft.trim()).map_err(|e| format!("{e}"))?;
        let guid = parse_hex32(guid_hex).map_err(|e| format!("{e}"))?;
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
        // Signature of `contracts/external/rail-layerzero/OrbitraTestOFT.sol`: it also logs amountSentLD.
        let t_recv = keccak256(b"OFTReceived(bytes32,uint32,address,uint256,uint256)");
        let t_pkt = keccak256(b"PacketDelivered((uint32,bytes32,uint64),address)");
        let endpoint = parse_evm_address(SEPOLIA_ENDPOINT).map_err(|e| format!("{e}"))?;
        let topic = |l: &Value, i: usize| -> Option<[u8; 32]> {
            parse_hex32(l.get("topics")?.get(i)?.as_str()?).ok()
        };
        let word = |l: &Value, i: usize| -> Option<[u8; 32]> {
            let d = decode_hex_bytes(l.get("data")?.as_str()?).ok()?;
            d.get(i * 32..i * 32 + 32)?.try_into().ok()
        };
        let from =
            |l: &Value| -> Option<[u8; 20]> { parse_evm_address(l.get("address")?.as_str()?).ok() };
        let recv_log = logs
            .iter()
            .find(|l| {
                from(l) == Some(oft) && topic(l, 0) == Some(t_recv) && topic(l, 1) == Some(guid)
            })
            .ok_or("no OFTReceived log for guid from the registered OFT")?;
        let oft_b32 = evm_address_to_bytes32(&oft);
        // One transaction may deliver several packets: take the one whose fields hash to this GUID.
        let (nonce, src_eid, sender) = logs
            .iter()
            .filter(|l| {
                from(l) == Some(endpoint)
                    && topic(l, 0) == Some(t_pkt)
                    && word(l, 3) == Some(oft_b32)
            })
            .find_map(|l| {
                let src_eid = u32::from_be_bytes(word(l, 0)?[28..].try_into().ok()?);
                let sender = word(l, 1)?;
                let nonce = u64::from_be_bytes(word(l, 2)?[24..].try_into().ok()?);
                (compute_guid(nonce, src_eid, &sender, SEPOLIA_EID, &oft_b32) == guid)
                    .then_some((nonce, src_eid, sender))
            })
            .ok_or("no PacketDelivered log for this guid and the registered OFT")?;
        let to_b32 = topic(recv_log, 2).ok_or("no toAddress topic")?;
        let to = bytes32_to_evm_address(&to_b32).map_err(|e| format!("{e}"))?;
        let amount_b = word(recv_log, 2).ok_or("no amount word")?;
        if amount_b[..16] != [0u8; 16] {
            return Err("amount exceeds u128".to_owned());
        }
        let amount = u128::from_be_bytes(amount_b[16..].try_into().map_err(|_| "amount")?);
        let amount_sd = u64::try_from(amount).map_err(|_| "amount exceeds u64")?;
        let t_transfer = keccak256(b"Transfer(address,address,uint256)");
        // The OFT mints what it reports as received; two equal mints cannot be told apart.
        let mints = logs
            .iter()
            .filter(|l| {
                from(l) == Some(oft)
                    && topic(l, 0) == Some(t_transfer)
                    && topic(l, 1) == Some([0u8; 32])
                    && topic(l, 2) == Some(to_b32)
                    && word(l, 0) == Some(amount_b)
            })
            .count();
        if mints != 1 {
            return Err(format!("{mints} token transfers match the credited amount"));
        }
        let packet = encode_oft_packet(
            nonce,
            src_eid,
            &sender,
            SEPOLIA_EID,
            &oft_b32,
            &to_b32,
            amount_sd,
        )
        .map_err(|e| format!("{e}"))?;
        let mut pl = Vec::with_capacity(72);
        pl.extend_from_slice(&guid);
        pl.extend_from_slice(&packet[113..153]);
        Ok(SepoliaCredit {
            recv: LzDestinationReceiveEvent {
                guid: guid_hex.to_owned(),
                src_eid,
                dst_eid: SEPOLIA_EID,
                network: NetworkId::Eip15511155111,
                tx_hash: dst_tx.to_owned(),
                payload_hash: hex_encode_prefixed(&keccak256(&pl)),
                recipient: hex_encode_prefixed(&to),
                amount_received_ld: amount.to_string(),
                fee: "0".to_owned(),
                observed_at: observed_at.to_owned(),
            },
            packet,
            transferred: amount.to_string(),
            height: block_no,
            block_hash: block_hash.to_owned(),
        })
    }

    async fn fetch_soroban_native_fee(
        &self,
        beneficiary: &str,
        gross: i128,
    ) -> Result<i128, String> {
        let rpc_url = self.cfg.soroban_rpc_url.trim();
        let oft_contract = self.cfg.oft_contract.trim();
        if rpc_url.is_empty() || oft_contract.is_empty() || self.cfg.dst_eid == 0 {
            return Err("layerzero soroban rpc or oft_contract not configured".to_owned());
        }
        let ben_bytes = parse_evm_address(beneficiary).unwrap_or([0x22u8; 20]);
        let tx_xdr = build_quote_send_sim_tx_xdr(oft_contract, ben_bytes, gross)?;
        let payload = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "simulateTransaction",
            "params": {
                "transaction": tx_xdr,
            }
        });
        let body = self
            .send_with_retry(|| self.http.post(rpc_url).json(&payload).send())
            .await?;
        let val: Value =
            serde_json::from_str(&body).map_err(|e| format!("soroban quote JSON: {e}"))?;
        if let Some(err) = val.pointer("/result/error").and_then(Value::as_str) {
            return Err(format!("soroban simulateTransaction failed: {err}"));
        }
        let fee = if let Some(xdr_b64) =
            val.pointer("/result/results/0/xdr").and_then(Value::as_str)
        {
            decode_soroban_i128_scval(xdr_b64)?
        } else {
            let fee_raw = val
                .get("result")
                .and_then(|r| {
                    r.get("quotedNativeFee")
                        .or_else(|| r.get("nativeFee"))
                        .or_else(|| r.get("fee"))
                })
                .ok_or_else(|| {
                    "missing quotedNativeFee or results[0].xdr in soroban simulateTransaction response"
                        .to_owned()
                })?;
            if let Some(u) = fee_raw.as_u64() {
                i128::from(u)
            } else if let Some(s) = fee_raw.as_str() {
                s.trim()
                    .parse::<i128>()
                    .map_err(|_| "invalid nativeFee string".to_owned())?
            } else {
                return Err("unsupported nativeFee type".to_owned());
            }
        };
        if fee <= 0 {
            return Err("quoted native fee must be positive".to_owned());
        }
        Ok(fee)
    }
}

impl RailV1 for LiveOftRail {
    async fn capabilities(&self) -> Result<Vec<RouteCapability>, DomainError> {
        let lz_ok = self.check_lz_scan_health().await.unwrap_or(false);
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
        let sepolia_ok = if self.cfg.sepolia_rpc_url.trim().is_empty() {
            false
        } else {
            let p = json!({"jsonrpc":"2.0","id":1,"method":"eth_chainId","params":[]});
            self.send_with_retry(|| self.http.post(&self.cfg.sepolia_rpc_url).json(&p).send())
                .await
                .is_ok()
        };
        let configured = !self.cfg.oft_contract.trim().is_empty() && self.cfg.dst_eid != 0;
        let ready = lz_ok && soroban_ok && sepolia_ok && configured;
        Ok(vec![RouteCapability {
            route: RouteId::OftStellarSepoliaOrblzV1,
            source: NetworkId::StellarTestnet,
            destination: NetworkId::Eip15511155111,
            asset: ORBLZ_SOURCE_ASSET_ID.to_owned(),
            destination_asset: ORBLZ_DESTINATION_ASSET_ID.to_owned(),
            actions: vec![Action::Transfer],
            evidence: EvidenceLevel::Unverified,
            available: ready,
            reason: format!(
                "Live LayerZero check (lzScan={lz_ok}, soroban={soroban_ok}, sepolia={sepolia_ok}, configured={configured})"
            ),
            checked_at: format_now_rfc3339(),
        }])
    }

    async fn quote(&self, req: QuoteRequest) -> Result<Quote, DomainError> {
        let gross = OftRail::validate_quote_request(&req).map_err(|_| DomainError::Unavailable)?;
        let quoted_native_fee = self
            .fetch_soroban_native_fee(&req.beneficiary, gross)
            .await
            .map_err(|_| DomainError::Unavailable)?;
        let policy_native_cap = if self.cfg.policy_native_cap > 0 {
            self.cfg.policy_native_cap
        } else {
            return Err(DomainError::Unavailable);
        };
        let now = now_unix_secs();
        let org_id = if self.cfg.org_id.trim().is_empty() {
            derive_uuid_from_parts("lz:org", &[req.treasury_id.as_bytes()], 0)
        } else {
            self.cfg.org_id.trim().to_owned()
        };
        let quote_id = derive_uuid_from_parts(
            "lz:quote",
            &[
                org_id.as_bytes(),
                self.cfg.oft_contract.as_bytes(),
                &self.cfg.dst_eid.to_be_bytes(),
                req.gross.as_bytes(),
            ],
            now,
        );
        let params = OftQuoteFixtureParams {
            quote_id,
            org_id,
            quoted_native_fee,
            policy_native_cap,
            policy_minimum: None,
            expires_at: format_unix_rfc3339(now + 120),
        };
        OftRail::build_quote_fixture(&req, &params).map_err(|_| DomainError::Unavailable)
    }

    async fn prepare(&self, intent: BoundIntent) -> Result<Prepared, DomainError> {
        if self.cfg.oft_contract.trim().is_empty() || self.cfg.dst_eid == 0 {
            return Err(DomainError::Unavailable);
        }
        let now = now_unix_secs();
        let param = OftRail::build_send_param_from_intent(&intent, now)
            .map_err(|_| DomainError::Unavailable)?;
        let digest = hex_encode_prefixed(&intent.nonce);
        let id = derive_uuid_from_parts(
            "lz:prepare",
            &[
                self.cfg.oft_contract.as_bytes(),
                &intent.epoch,
                &intent.nonce,
                intent.treasury.as_bytes(),
            ],
            now,
        );
        let exp_unix = intent.deadline.min(now + 600);
        Ok(Prepared {
            id,
            phase: Phase::Dispatch,
            network: NetworkId::StellarTestnet,
            signer: intent.proposer,
            unsigned: format!(
                "oft:contract={}:dst={}:amount={}",
                self.cfg.oft_contract.trim(),
                param.dst_eid,
                param.amount_ld
            ),
            digest,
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
    recv: LzDestinationReceiveEvent,
    packet: Vec<u8>,
    transferred: String,
    height: u64,
    block_hash: String,
}

#[cfg(test)]
fn hex_body(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn hex_u64(s: &str) -> Result<u64, String> {
    u64::from_str_radix(s.trim_start_matches("0x"), 16).map_err(|e| e.to_string())
}

fn parse_lz_scan_oft_fields(body: &str) -> Result<(String, u64), String> {
    let val: Value =
        serde_json::from_str(body).map_err(|e| format!("invalid LZ Scan JSON: {e}"))?;
    let entry = val
        .get("data")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .unwrap_or(&val);

    if let Some(payload_hex) = entry
        .pointer("/source/tx/payload")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        let raw = decode_hex_bytes(payload_hex)?;
        if raw.len() >= 40 {
            let mut recipient_20 = [0u8; 20];
            recipient_20.copy_from_slice(&raw[12..32]);
            let amount_sd = u64::from_be_bytes([
                raw[32], raw[33], raw[34], raw[35], raw[36], raw[37], raw[38], raw[39],
            ]);
            if amount_sd == 0 {
                return Err("amountSd must be positive".to_owned());
            }
            return Ok((hex_encode_prefixed(&recipient_20), amount_sd));
        }
    }

    let recipient = entry
        .get("recipient")
        .and_then(Value::as_str)
        .or_else(|| {
            entry
                .get("destination")
                .and_then(|d| d.get("address").or_else(|| d.get("recipient")))
                .and_then(Value::as_str)
        })
        .ok_or_else(|| "missing recipient in LZ Scan payload".to_owned())?;
    let _ = parse_evm_address(recipient).map_err(|e| format!("invalid recipient: {e:?}"))?;

    let amt_val = entry
        .get("amountSd")
        .or_else(|| entry.get("amount_sd"))
        .or_else(|| entry.get("amount"))
        .ok_or_else(|| "missing amountSd in LZ Scan payload".to_owned())?;
    let amount_sd = if let Some(u) = amt_val.as_u64() {
        u
    } else if let Some(s) = amt_val.as_str() {
        s.trim()
            .parse::<u64>()
            .map_err(|_| "invalid amountSd string".to_owned())?
    } else {
        return Err("unsupported amountSd type".to_owned());
    };
    if amount_sd == 0 {
        return Err("amountSd must be positive".to_owned());
    }
    Ok((recipient.to_owned(), amount_sd))
}

fn decode_hex_bytes(raw: &str) -> Result<Vec<u8>, String> {
    let hex_str = raw.trim().strip_prefix("0x").unwrap_or(raw.trim());
    if !hex_str.len().is_multiple_of(2) {
        return Err("odd hex payload length".to_owned());
    }
    let mut out = Vec::with_capacity(hex_str.len() / 2);
    for i in (0..hex_str.len()).step_by(2) {
        let b = u8::from_str_radix(&hex_str[i..i + 2], 16)
            .map_err(|_| "invalid hex byte in payload".to_owned())?;
        out.push(b);
    }
    Ok(out)
}

fn build_quote_send_sim_tx_xdr(
    contract_strkey: &str,
    beneficiary: [u8; 20],
    gross: i128,
) -> Result<String, String> {
    let contract_id = decode_stellar_strkey(contract_strkey, Some(StellarAddressKind::Contract))
        .map_err(|e| format!("invalid OFT Soroban contract ID: {e}"))?;
    let mut out = Vec::with_capacity(192);
    // EnvelopeType::EnvelopeTypeTx (2)
    out.extend_from_slice(&2u32.to_be_bytes());
    // sourceAccount: KEY_TYPE_ED25519 (0) + 32 zero bytes (accepted by Soroban simulateTransaction)
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&[0u8; 32]);
    // fee (u32), seqNum (u64), Preconditions NONE (0), Memo NONE (0)
    out.extend_from_slice(&100u32.to_be_bytes());
    out.extend_from_slice(&1u64.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    // operations len = 1, op sourceAccount None (0), INVOKE_HOST_FUNCTION (24)
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&24u32.to_be_bytes());
    // HostFunction: HOST_FUNCTION_TYPE_INVOKE_CONTRACT (0)
    out.extend_from_slice(&0u32.to_be_bytes());
    // SCAddress CONTRACT (1) + 32-byte contract hash
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(&contract_id);
    // SCSymbol "quote_send" (10 bytes + 2 zero pad)
    out.extend_from_slice(&10u32.to_be_bytes());
    out.extend_from_slice(b"quote_send");
    out.extend_from_slice(&[0u8; 2]);
    // args len = 2: SCV_BYTES (13, 20 bytes) + SCV_I128 (10, hi + lo)
    out.extend_from_slice(&2u32.to_be_bytes());
    out.extend_from_slice(&13u32.to_be_bytes());
    out.extend_from_slice(&20u32.to_be_bytes());
    out.extend_from_slice(&beneficiary);
    out.extend_from_slice(&10u32.to_be_bytes());
    let hi = (gross >> 64) as i64;
    let lo = gross as u64;
    out.extend_from_slice(&hi.to_be_bytes());
    out.extend_from_slice(&lo.to_be_bytes());
    // auth len = 0, TransactionExt = 0, signatures len = 0
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    Ok(b64_encode(&out))
}

fn decode_soroban_i128_scval(xdr_b64: &str) -> Result<i128, String> {
    let raw = b64_decode(xdr_b64)?;
    if raw.len() != 20 || raw[0..4] != 10u32.to_be_bytes() {
        return Err("unexpected Soroban SCVal return type (expected SCV_I128)".to_owned());
    }
    let hi = i64::from_be_bytes(raw[4..12].try_into().map_err(|_| "hi")?);
    let lo = u64::from_be_bytes(raw[12..20].try_into().map_err(|_| "lo")?);
    Ok((i128::from(hi) << 64) | i128::from(lo))
}

fn b64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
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
    async fn live_oft_rail_observes_lz_scan_json_over_http() {
        let body = "{\"guid\":\"0x1111111111111111111111111111111111111111111111111111111111111111\",\"srcEid\":40600,\"dstEid\":40161,\"status\":\"INFLIGHT\",\"payloadHash\":\"0x2222222222222222222222222222222222222222222222222222222222222222\",\"recipient\":\"0xabcdefabcdefabcdefabcdefabcdefabcdefabcd\",\"amountSd\":250000}";
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
            String::from_utf8_lossy(&buf[..n]).into_owned()
        });

        let rail = LiveOftRail::new(LayerZeroRpcConfig {
            lz_scan_base_url: format!("http://{addr}"),
            retry_delays: vec![Duration::from_millis(5)],
            ..LayerZeroRpcConfig::default()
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
            .expect("live oft observe");
        assert!(facts.len() >= 2);
        let request = server.await.unwrap();
        assert!(request.starts_with("GET /v1/messages/tx/aaaa"), "{request}");
    }

    #[tokio::test]
    async fn live_oft_rail_quotes_via_soroban_and_fails_closed_when_unconfigured() {
        let quote_req = QuoteRequest {
            treasury_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            account_id: "00000000-0000-4000-8000-000000000002".to_owned(),
            route: RouteId::OftStellarSepoliaOrblzV1,
            asset: ORBLZ_SOURCE_ASSET_ID.to_owned(),
            gross: "1000000".to_owned(),
            beneficiary: "0xabcdefabcdefabcdefabcdefabcdefabcdefabcd".to_owned(),
            action: Action::Transfer,
        };
        let unconfigured = LiveOftRail::new(LayerZeroRpcConfig::default()).unwrap();
        assert_eq!(
            unconfigured.quote(quote_req.clone()).await,
            Err(DomainError::Unavailable)
        );

        let sim_body = "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"quotedNativeFee\":\"245000\"}}";
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            sim_body.len(),
            sim_body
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

        let configured = LiveOftRail::new(LayerZeroRpcConfig {
            soroban_rpc_url: format!("http://{addr}"),
            oft_contract: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".to_owned(),
            dst_eid: SEPOLIA_EID,
            retry_delays: vec![Duration::from_millis(5)],
            ..LayerZeroRpcConfig::default()
        })
        .unwrap();
        let q = configured.quote(quote_req).await.expect("live oft quote");
        assert_ne!(q.id, "00000000-0000-4000-8000-000000000001");
        assert_ne!(q.expires_at, "2026-12-18T12:02:00Z");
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
                let req = String::from_utf8_lossy(&buf).to_string();
                let body = h(&req);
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

    const OFT: &str = "0x4444444444444444444444444444444444444444";
    const TO: [u8; 20] = [0xAB; 20];
    const AMT: u64 = 100_000;

    fn peer_strkey() -> String {
        crate::packet::encode_stellar_strkey(StellarAddressKind::Contract, &[0x55u8; 32])
    }

    fn guid() -> [u8; 32] {
        let oft = evm_address_to_bytes32(&parse_evm_address(OFT).unwrap());
        crate::packet::compute_guid(1, STELLAR_TESTNET_EID, &[0x55u8; 32], SEPOLIA_EID, &oft)
    }

    fn word_u(v: u128) -> String {
        format!("{v:064x}")
    }

    fn scan_body() -> String {
        let mut p = [0u8; 40];
        p[12..32].copy_from_slice(&TO);
        p[32..40].copy_from_slice(&AMT.to_be_bytes());
        let mut pl = guid().to_vec();
        pl.extend_from_slice(&evm_address_to_bytes32(&TO));
        pl.extend_from_slice(&AMT.to_be_bytes());
        format!(
            "{{\"data\":[{{\"guid\":\"{}\",\"payloadHash\":\"{}\",\"pathway\":{{\"srcEid\":40600,\"dstEid\":40161}},\"status\":{{\"name\":\"DELIVERED\"}},\"source\":{{\"tx\":{{\"txHash\":\"0xaaaa\",\"payload\":\"{}\"}}}},\"destination\":{{\"tx\":{{\"txHash\":\"0xdddd\"}}}}}}]}}",
            hex_encode_prefixed(&guid()),
            hex_encode_prefixed(&keccak256(&pl)),
            hex_body(&p)
        )
    }

    /// Receipt with the real endpoint/OFT logs; `amount` is what the OFT log claims was credited.
    fn receipt(amount: u128) -> String {
        receipt_with(amount, &[(OFT, amount), (OFT, 777)])
    }

    /// `mints`: (emitter, amount) of the `Transfer(0x0, TO, amount)` logs in the receipt.
    fn receipt_with(amount: u128, mints: &[(&str, u128)]) -> String {
        let oft_l = OFT.to_owned();
        let pkt =
            format!(
            "{{\"address\":\"{SEPOLIA_ENDPOINT}\",\"topics\":[\"{}\"],\"data\":\"0x{}{}{}{}\"}}",
            hex_encode_prefixed(&keccak256(b"PacketDelivered((uint32,bytes32,uint64),address)")),
            word_u(STELLAR_TESTNET_EID.into()),
            hex_body(&[0x55u8; 32]),
            word_u(1),
            hex_body(&evm_address_to_bytes32(&parse_evm_address(OFT).unwrap()))
        );
        let rcv = format!(
            "{{\"address\":\"{oft_l}\",\"topics\":[\"{}\",\"{}\",\"{}\"],\"data\":\"0x{}{}{}\"}}",
            hex_encode_prefixed(&keccak256(
                b"OFTReceived(bytes32,uint32,address,uint256,uint256)"
            )),
            hex_encode_prefixed(&guid()),
            hex_encode_prefixed(&evm_address_to_bytes32(&TO)),
            word_u(STELLAR_TESTNET_EID.into()),
            word_u(amount),
            word_u(amount)
        );
        // Another packet to the same OFT is delivered first in the same transaction.
        let other = pkt.replacen(&word_u(1), &word_u(9), 1);
        let transfers: String = mints
            .iter()
            .map(|(emitter, v)| {
                format!(
                    ",{{\"address\":\"{emitter}\",\"topics\":[\"{}\",\"0x{}\",\"{}\"],\"data\":\"0x{}\"}}",
                    hex_encode_prefixed(&keccak256(b"Transfer(address,address,uint256)")),
                    word_u(0),
                    hex_encode_prefixed(&evm_address_to_bytes32(&TO)),
                    word_u(*v)
                )
            })
            .collect();
        format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{{\"status\":\"0x1\",\"blockNumber\":\"0x10\",\"blockHash\":\"0x{}\",\"logs\":[{other},{pkt},{rcv}{transfers}]}}}}",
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
                    "{{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{{\"number\":\"0x{n:x}\",\"hash\":\"0x{}\"}}}}",
                    h.repeat(32)
                )
            } else {
                // Balances: a second transfer of 777 reached the same beneficiary in this block.
                let v = if req.contains("blockHash") {
                    5 + u128::from(AMT) + 777
                } else {
                    5
                };
                format!("{{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":\"0x{v:064x}\"}}")
            }
        }
    }

    async fn observe_delivered(
        rpc: Option<impl Fn(&str) -> String + Send + 'static>,
    ) -> Vec<RailFact> {
        observe_scan(scan_body(), rpc).await.expect("observe")
    }

    #[tokio::test]
    async fn scan_record_must_name_this_source_transaction() {
        let rpc = || Some(eth_mock(receipt(AMT.into())));
        let other = scan_body().replace("0xaaaa", "0xbbbb");
        assert!(matches!(
            observe_scan(other, rpc()).await,
            Err(DomainError::Unavailable)
        ));
        let unnamed = scan_body().replace(r#""txHash":"0xaaaa","#, "");
        let f = observe_scan(unnamed, rpc()).await.expect("observe");
        assert!(!has_credit(&f), "{f:?}");
    }

    async fn observe_scan(
        scan: String,
        rpc: Option<impl Fn(&str) -> String + Send + 'static>,
    ) -> Result<Vec<RailFact>, DomainError> {
        let scan_url = serve(move |_| scan.clone()).await;
        let sepolia_rpc_url = match rpc {
            Some(h) => serve(h).await,
            None => String::new(),
        };
        let rail = LiveOftRail::new(LayerZeroRpcConfig {
            lz_scan_base_url: scan_url,
            sepolia_rpc_url,
            sepolia_oft: OFT.to_owned(),
            oft_contract: peer_strkey(),
            retry_delays: vec![Duration::from_millis(5)],
            ..LayerZeroRpcConfig::default()
        })
        .unwrap();
        rail.observe(ChainTransaction {
            id: "00000000-0000-4000-8000-000000000011".to_owned(),
            org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            network: NetworkId::StellarTestnet,
            tx_hash: "0xaaaa".to_owned(),
            height: "6286384".to_owned(),
            block_hash: "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
                .to_owned(),
            result: Outcome::Confirmed,
            fee_asset: "stellar:testnet/native/XLM".to_owned(),
            fee: "1822937".to_owned(),
            observed_at: "2026-12-18T12:00:00Z".to_owned(),
        })
        .await
    }

    fn has_credit(f: &[RailFact]) -> bool {
        f.iter().any(|x| matches!(x, RailFact::Credit(_)))
    }

    #[tokio::test]
    async fn delivered_with_chain_proven_credit_completes() {
        let f = observe_delivered(Some(eth_mock(receipt(AMT.into())))).await;
        assert!(has_credit(&f), "{f:?}");
        assert!(f.iter().any(|x| matches!(x, RailFact::Source(t)
            if t.network == NetworkId::Eip15511155111 && t.height == "16")));
    }

    #[tokio::test]
    async fn unfinalized_or_reorged_receipt_stays_pending() {
        for (head, canonical) in [(0x0f, "ee"), (0x20, "dd")] {
            let rpc = eth_mock_at(receipt(AMT.into()), head, canonical);
            let f = observe_delivered(Some(rpc)).await;
            assert!(!has_credit(&f), "{head} {canonical}");
            assert!(!f.iter().any(|x| matches!(x, RailFact::Dispute(_))));
        }
    }

    #[tokio::test]
    async fn exploit_delivered_plus_unrelated_successful_tx_never_completes() {
        // Successful Sepolia tx with no OFTReceived/PacketDelivered logs for this guid.
        let unrelated = "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"status\":\"0x1\",\"blockNumber\":\"0x10\",\"blockHash\":\"0x01\",\"logs\":[]}}".to_owned();
        let f = observe_delivered(Some(eth_mock(unrelated))).await;
        assert!(!has_credit(&f));
        // Bare status-only receipt (the old accepted shape) is also not proof.
        let bare = "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"status\":\"0x1\"}}".to_owned();
        assert!(!has_credit(&observe_delivered(Some(eth_mock(bare))).await));
    }

    #[tokio::test]
    async fn unconfigured_or_unreadable_destination_is_unknown_not_complete() {
        assert!(!has_credit(
            &observe_delivered(None::<fn(&str) -> String>).await
        ));
        let down = |_: &str| "{\"error\":\"x\"}".to_owned();
        assert!(!has_credit(&observe_delivered(Some(down)).await));
    }

    #[tokio::test]
    async fn missing_foreign_or_duplicate_token_transfer_is_unknown() {
        let amt = u128::from(AMT);
        let other = "0x9999999999999999999999999999999999999999";
        for mints in [
            vec![],
            vec![(other, amt)],
            vec![(OFT, 777)],
            vec![(OFT, amt), (OFT, amt)],
        ] {
            let f = observe_delivered(Some(eth_mock(receipt_with(amt, &mints)))).await;
            assert!(!has_credit(&f), "{mints:?}");
            assert!(!f.iter().any(|x| matches!(x, RailFact::Dispute(_))));
        }
        // The chain itself credited another amount than was sent: refuted, not unknown.
        let f = observe_delivered(Some(eth_mock(receipt(999)))).await;
        assert!(!has_credit(&f));
        assert!(f.iter().any(|x| matches!(x, RailFact::Dispute(_))));
    }

    #[test]
    fn orblz_gate_rejects_reverse_wrong_asset_and_action() {
        use crate::packet::validate_orblz_request as v;
        assert!(v(
            SEPOLIA_EID,
            STELLAR_TESTNET_EID,
            ORBLZ_SOURCE_ASSET_ID,
            "TRANSFER"
        )
        .is_err());
        assert!(v(STELLAR_TESTNET_EID, SEPOLIA_EID, "runtime:USDC", "TRANSFER").is_err());
        assert!(v(
            STELLAR_TESTNET_EID,
            SEPOLIA_EID,
            ORBLZ_SOURCE_ASSET_ID,
            "REFERENCE_DEPOSIT"
        )
        .is_err());
        assert!(v(
            STELLAR_TESTNET_EID,
            SEPOLIA_EID,
            ORBLZ_SOURCE_ASSET_ID,
            "TRANSFER"
        )
        .is_ok());
    }
}
