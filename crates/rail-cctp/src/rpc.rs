use crate::message::{
    decode_stellar_strkey, hex_encode_prefixed, message_to_stellar_units, parse_evm_address,
    sha256, validate_message_route, validate_outbound_message, CctpV2Message,
    OutboundMessageContext, SEPOLIA_DOMAIN, SEPOLIA_MESSENGER, SEPOLIA_NATIVE_ASSET_ID,
    SEPOLIA_TRANSMITTER, SEPOLIA_USDC_ASSET_ID, SEPOLIA_USDC_ERC20,
    STANDARD_MIN_FINALITY_THRESHOLD, STELLAR_MESSENGER, STELLAR_NATIVE_ASSET_ID,
    STELLAR_TESTNET_DOMAIN, STELLAR_USDC_ASSET_ID, STELLAR_USDC_SAC,
};
use crate::observe::{
    bind_attestation_to_message, extract_attestation_metadata, observe_circle,
    parse_attestation_fixture_json, AttestationReceipt, CircleObservationContext,
    ReceiveMessageLog,
};
use crate::prepare::{
    prepare_burn_once, prepare_funding, prepare_mint, MintTarget, OutboundBurnConfig,
    PrepareFundingParams, PrepareMintParams, RecordedBurn,
};
use crate::{CircleRail, QuoteFixtureParams, CCTP_HEALTH_MAX_AGE_SECS};
use orbitra_rail_common::{
    evm_block_finalized, insert_destination_tx, Action, BoundIntent, ChainTransaction, DomainError,
    EvidenceLevel, FundingV1, Incident, MintV1, NetworkId, Outcome, Prepared, ProviderMessage,
    Quote, QuoteRequest, RailFact, RailV1, RouteCapability, RouteId,
};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use stellar_xdr::curr::{
    AccountId, ContractId, Hash, HostFunction, Int128Parts, InvokeContractArgs,
    InvokeHostFunctionOp, Limits, Memo, MuxedAccount, Operation, OperationBody, Preconditions,
    PublicKey, ReadXdr, ScAddress, ScSymbol, ScVal, SequenceNumber, Transaction,
    TransactionEnvelope, TransactionExt, TransactionV1Envelope, Uint256, WriteXdr,
};

pub const DEFAULT_IRIS_SANDBOX_URL: &str = "https://iris-api-sandbox.circle.com";
pub const DEFAULT_SOROBAN_TESTNET_RPC: &str = "https://soroban-testnet.stellar.org";
pub const DEFAULT_SEPOLIA_CHAIN_ID: u64 = 11_155_111;
pub const DEFAULT_HTTP_TIMEOUT_SECS: u64 = 10;

const CCTP_V2_MESSAGE_RECEIVED_TOPIC: &str =
    "0xff48c13eda96b1cceacc6b9edeedc9e9db9d6226afbc30146b720c19d3addb1c";
const CCTP_V2_MINT_AND_WITHDRAW_TOPIC: &str =
    "0x50c55e915134d457debfa58eb6f4342956f8b0616d51a89a3659360178e1ab63";

#[derive(Clone, Debug)]
pub struct CctpRpcConfig {
    pub iris_base_url: String,
    pub soroban_rpc_url: String,
    pub sepolia_rpc_url: String,
    pub timeout: Duration,
    pub retry_delays: Vec<Duration>,
    pub vault_address: [u8; 20],
    pub reference_deposit_address: [u8; 20],
    pub message_transmitter_address: [u8; 20],
    pub relayer_address: [u8; 20],
    pub treasury_b32: [u8; 32],
    pub epoch: [u8; 32],
    pub org_id: String,
}

impl Default for CctpRpcConfig {
    fn default() -> Self {
        Self {
            iris_base_url: DEFAULT_IRIS_SANDBOX_URL.to_owned(),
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
            vault_address: [0u8; 20],
            reference_deposit_address: [0u8; 20],
            message_transmitter_address: [0u8; 20],
            relayer_address: [0u8; 20],
            treasury_b32: [0u8; 32],
            epoch: [0u8; 32],
            org_id: String::new(),
        }
    }
}

type Probe = Option<(Vec<RouteCapability>, u64)>;

/// Durable pre-burn evidence for one source tx. `Contested`: another outflow from the same burner
/// may fall between the snapshot and the burn, so the balance delta proves nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreBurn {
    Snapshot { burner: String, balance: u64 },
    Contested,
}

/// The burn the stored intent authorised. Amounts are 7-decimal Stellar units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpectedBurn {
    pub treasury: [u8; 32],
    pub digest: [u8; 32],
    pub beneficiary: [u8; 20],
    pub gross: i128,
}

#[derive(Clone, Debug)]
pub struct LiveCircleRail {
    cfg: CctpRpcConfig,
    http: reqwest::Client,
    /// Burns this process knows about, keyed by intent digest. The submitter records them.
    burns: Arc<Mutex<Vec<RecordedBurn>>>,
    /// Last capability probe and when it ran.
    probe: Arc<Mutex<Probe>>,
    /// Pre-burn evidence per source tx id, loaded from the durable store by the observer (Soroban RPC
    /// has no historical reads). Absent = unobserved (Pending); `Contested` = UNKNOWN, never credit.
    pre_burn: Arc<Mutex<Vec<(String, PreBurn)>>>,
    /// Stored intent terms per source tx id. Absent = nothing to compare with, so never credit.
    expected: Arc<Mutex<Vec<(String, ExpectedBurn)>>>,
}

impl LiveCircleRail {
    pub fn new(cfg: CctpRpcConfig) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .timeout(cfg.timeout)
            .user_agent("orbitra-rail-cctp/0.1.0")
            .build()
            .map_err(|e| format!("reqwest client build: {e}"))?;
        Ok(Self {
            cfg,
            http,
            burns: Arc::default(),
            probe: Arc::default(),
            pre_burn: Arc::default(),
            expected: Arc::default(),
        })
    }

    /// Record a burn attempt before/after submit. `tx_hash: None` marks a lost submit response:
    /// any later prepare for the same intent digest is refused (`SecondBurn`).
    pub fn record_burn(&self, digest: [u8; 32], tx_hash: Option<String>) {
        let mut g = self.burns.lock().unwrap_or_else(|e| e.into_inner());
        match g.iter_mut().find(|r| r.digest == digest) {
            Some(r) => {
                if r.tx_hash.is_none() {
                    r.tx_hash = tx_hash;
                }
            }
            None => g.push(RecordedBurn { digest, tx_hash }),
        }
    }

    #[cfg(test)]
    pub(crate) fn seed_probe(&self, available: bool, at: u64) {
        let mut caps = CircleRail::capabilities_fixture();
        for c in &mut caps {
            c.available = available;
        }
        *self.probe.lock().unwrap() = Some((caps, at));
    }

    /// Fail closed unless the route is a CCTP route, declared available and probed Healthy recently.
    fn gate_route(&self, route: &RouteId, now: u64) -> Result<(), DomainError> {
        CircleRail::require_cctp_route(route).map_err(|_| DomainError::Unavailable)?;
        let g = self.probe.lock().unwrap_or_else(|e| e.into_inner());
        let Some((caps, at)) = g.as_ref() else {
            return Err(DomainError::Unavailable);
        };
        let cap = caps
            .iter()
            .find(|c| &c.route == route)
            .ok_or(DomainError::Unavailable)?;
        let health = CircleRail::route_health(Some((cap.available, *at)), now);
        if CircleRail::usable(cap, health) {
            Ok(())
        } else {
            Err(DomainError::Unavailable)
        }
    }

    async fn ensure_route_usable(&self, route: &RouteId) -> Result<(), DomainError> {
        let now = now_unix_secs();
        let stale = {
            let g = self.probe.lock().unwrap_or_else(|e| e.into_inner());
            g.as_ref()
                .is_none_or(|(_, at)| now.saturating_sub(*at) > CCTP_HEALTH_MAX_AGE_SECS)
        };
        if stale {
            self.fetch_capabilities_live()
                .await
                .map_err(|_| DomainError::Unavailable)?;
        }
        self.gate_route(route, now)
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

    pub async fn fetch_iris_fee_units(
        &self,
        src_domain: u32,
        dst_domain: u32,
    ) -> Result<u64, String> {
        let base = self.cfg.iris_base_url.trim_end_matches('/');
        let url = format!("{base}/v2/burn/USDC/fees/{src_domain}/{dst_domain}");
        let body = self.send_with_retry(|| self.http.get(&url).send()).await?;
        let parsed: Value =
            serde_json::from_str(&body).map_err(|e| format!("invalid Iris fee JSON: {e}"))?;
        if let Some(arr) = parsed.as_array() {
            for item in arr {
                if let Some(fee) = item.get("minimumFee").and_then(Value::as_u64) {
                    return Ok(fee);
                }
            }
        }
        if let Some(fee) = parsed.get("minimumFee").and_then(Value::as_u64) {
            return Ok(fee);
        }
        Err("Iris fee response missing minimumFee".to_owned())
    }

    pub async fn check_soroban_health(&self) -> Result<bool, String> {
        let payload = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "getHealth"
        });
        let url = self.cfg.soroban_rpc_url.clone();
        let body = self
            .send_with_retry(|| self.http.post(&url).json(&payload).send())
            .await?;
        let v: Value = serde_json::from_str(&body).map_err(|e| format!("soroban JSON: {e}"))?;
        Ok(v.get("result")
            .and_then(|r| r.get("status"))
            .and_then(Value::as_str)
            == Some("healthy"))
    }

    /// Read `burner`'s token balance and the current ledger sequence. The caller persists both,
    /// keyed by preparation id, before anything is signed.
    pub async fn read_pre_burn(&self, burner: &str) -> Result<(u64, u64), String> {
        let balance = self
            .soroban_u64("balance", vec![ScVal::Address(sc_address(burner)?)])
            .await?;
        let payload = json!({"jsonrpc":"2.0","id":1,"method":"getLatestLedger"});
        let url = self.cfg.soroban_rpc_url.clone();
        let body = self
            .send_with_retry(|| self.http.post(&url).json(&payload).send())
            .await?;
        let v: Value = serde_json::from_str(&body).map_err(|e| format!("soroban JSON: {e}"))?;
        let ledger = v
            .pointer("/result/sequence")
            .and_then(Value::as_u64)
            .ok_or("getLatestLedger missing sequence")?;
        Ok((balance, ledger))
    }

    /// Feed persisted pre-burn evidence for `tx_id` (the observer reads it from the store).
    pub fn load_pre_burn(&self, tx_id: &str, evidence: PreBurn) {
        let mut g = self.pre_burn.lock().unwrap_or_else(|e| e.into_inner());
        g.retain(|(id, _)| id != tx_id);
        g.push((tx_id.to_owned(), evidence));
    }

    /// Bind `tx_id` to the stored intent; without it an outbound burn stays pending.
    pub fn expect_burn(&self, tx_id: &str, burn: ExpectedBurn) {
        let mut g = self.expected.lock().unwrap_or_else(|e| e.into_inner());
        g.retain(|(id, _)| id != tx_id);
        g.push((tx_id.to_owned(), burn));
    }

    /// `None`: the intent or the pinned vault is unknown. `Some(false)`: the signed message is
    /// not the burn that intent authorised.
    fn matches_expected_burn(&self, tx_id: &str, msg: &CctpV2Message) -> Option<bool> {
        let expected = {
            let g = self.expected.lock().unwrap_or_else(|e| e.into_inner());
            g.iter().find(|(id, _)| id == tx_id)?.1.clone()
        };
        if self.cfg.vault_address == [0u8; 20] || self.cfg.reference_deposit_address == [0u8; 20] {
            return None;
        }
        let ctx = OutboundMessageContext {
            expected_treasury: expected.treasury,
            expected_vault: self.cfg.vault_address,
            expected_reference_deposit: Some(self.cfg.reference_deposit_address),
            require_attested: true,
        };
        Some(validate_outbound_message(msg, &ctx).is_ok_and(|hook| {
            hook.digest == expected.digest
                && hook.beneficiary == expected.beneficiary
                && message_to_stellar_units(msg.body.amount) == Ok(expected.gross)
        }))
    }

    /// Simulate a read-only call on the USDC SAC and decode an i128 result into u64.
    async fn soroban_u64(&self, func: &str, args: Vec<ScVal>) -> Result<u64, String> {
        let contract =
            decode_stellar_strkey(STELLAR_USDC_SAC, None).map_err(|e| format!("{e:?}"))?;
        let envelope = simulate_envelope(contract, func, args)?;
        let payload = json!({"jsonrpc":"2.0","id":1,"method":"simulateTransaction","params":{"transaction": envelope}});
        let url = self.cfg.soroban_rpc_url.clone();
        let body = self
            .send_with_retry(|| self.http.post(&url).json(&payload).send())
            .await?;
        // The SAC traps #13 for a G account with no trustline: it holds none, which is a known zero.
        if func == "balance" && is_missing_trustline(&body) {
            return Ok(0);
        }
        parse_simulated_u64(&body)
    }

    /// (balance before/after burn, allowance left to the messenger). Any unreadable part => None.
    async fn read_burn_evidence(&self, tx_id: &str) -> Option<((u64, u64), u64)> {
        let (burner, before) = {
            let g = self.pre_burn.lock().unwrap_or_else(|e| e.into_inner());
            match g
                .iter()
                .find(|(id, _)| id == tx_id)
                .map(|(_, e)| e.clone())?
            {
                PreBurn::Snapshot { burner, balance } => (burner, balance),
                PreBurn::Contested => return None,
            }
        };
        let from = ScVal::Address(sc_address(&burner).ok()?);
        let after = self.soroban_u64("balance", vec![from.clone()]).await.ok()?;
        let spender = ScVal::Address(sc_address(STELLAR_MESSENGER).ok()?);
        let residual = self
            .soroban_u64("allowance", vec![from, spender])
            .await
            .ok()?;
        Some(((before, after), residual))
    }

    pub async fn check_sepolia_chain_id(&self) -> Result<bool, String> {
        if self.cfg.sepolia_rpc_url.trim().is_empty() {
            return Ok(false);
        }
        let payload = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "eth_chainId",
            "params": []
        });
        let url = self.cfg.sepolia_rpc_url.clone();
        let body = self
            .send_with_retry(|| self.http.post(&url).json(&payload).send())
            .await?;
        let v: Value = serde_json::from_str(&body).map_err(|e| format!("sepolia JSON: {e}"))?;
        let hex = v
            .get("result")
            .and_then(Value::as_str)
            .ok_or_else(|| "missing eth_chainId result".to_owned())?;
        let parsed = u64::from_str_radix(hex.trim_start_matches("0x"), 16)
            .map_err(|e| format!("invalid chainId hex: {e}"))?;
        Ok(parsed == DEFAULT_SEPOLIA_CHAIN_ID)
    }

    pub async fn fetch_capabilities_live(&self) -> Result<Vec<RouteCapability>, String> {
        let iris_ok = self
            .fetch_iris_fee_units(STELLAR_TESTNET_DOMAIN, SEPOLIA_DOMAIN)
            .await
            .is_ok();
        let soroban_ok = self.check_soroban_health().await.unwrap_or(false);
        let sepolia_ok = self.check_sepolia_chain_id().await.unwrap_or(false);
        let ready = iris_ok && soroban_ok && sepolia_ok;
        let reason = if ready {
            "Circle Iris sandbox, Soroban RPC, and Sepolia RPC reachable".to_owned()
        } else {
            format!(
                "Live RPC incomplete (iris={iris_ok}, soroban={soroban_ok}, sepolia={sepolia_ok})"
            )
        };
        let checked_at = format_now_rfc3339();
        let caps = vec![
            RouteCapability {
                route: RouteId::CctpStellarSepoliaUsdcV1,
                source: NetworkId::StellarTestnet,
                destination: NetworkId::Eip15511155111,
                asset: STELLAR_USDC_ASSET_ID.to_owned(),
                destination_asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
                actions: vec![Action::ReferenceDeposit],
                evidence: EvidenceLevel::DocVerified,
                available: ready,
                reason: reason.clone(),
                checked_at: checked_at.clone(),
            },
            RouteCapability {
                route: RouteId::CctpSepoliaStellarUsdcV1,
                source: NetworkId::Eip15511155111,
                destination: NetworkId::StellarTestnet,
                asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
                destination_asset: STELLAR_USDC_ASSET_ID.to_owned(),
                actions: vec![Action::Transfer],
                evidence: EvidenceLevel::DocVerified,
                available: ready,
                reason,
                checked_at,
            },
        ];
        *self.probe.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((caps.clone(), now_unix_secs()));
        Ok(caps)
    }

    pub async fn quote_live(&self, req: &QuoteRequest) -> Result<Quote, String> {
        CircleRail::require_cctp_route(&req.route).map_err(|e| format!("{e:?}"))?;
        self.ensure_route_usable(&req.route)
            .await
            .map_err(|_| "route not usable (unavailable or unhealthy)".to_owned())?;
        let (src, dst) = match req.route {
            RouteId::CctpStellarSepoliaUsdcV1 => (STELLAR_TESTNET_DOMAIN, SEPOLIA_DOMAIN),
            RouteId::CctpSepoliaStellarUsdcV1 => (SEPOLIA_DOMAIN, STELLAR_TESTNET_DOMAIN),
            _ => return Err("unsupported route for LiveCircleRail".to_owned()),
        };
        let fee_units = self.fetch_iris_fee_units(src, dst).await?;
        let now_secs = now_unix_secs();
        let org_id = if self.cfg.org_id.trim().is_empty() {
            derive_uuid_from_parts("cctp:org", &[req.treasury_id.as_bytes()], 0)
        } else {
            self.cfg.org_id.trim().to_owned()
        };
        let quote_id = derive_uuid_from_parts(
            "cctp:quote",
            &[
                org_id.as_bytes(),
                req.treasury_id.as_bytes(),
                req.account_id.as_bytes(),
                req.gross.as_bytes(),
                req.beneficiary.as_bytes(),
            ],
            now_secs,
        );
        let params = QuoteFixtureParams {
            quote_id,
            org_id,
            fee_message_units: fee_units,
            policy_fee_cap_source: None,
            policy_minimum: None,
            native_cap: 5_000_000,
            expires_at: format_unix_rfc3339(now_secs + 120),
        };
        CircleRail
            .quote_fixture(req, &params)
            .map_err(|e| format!("cctp quote error: {e:?}"))
    }

    /// Configured MessageTransmitter, else the verified one from spec/route-matrix.yaml.
    fn sepolia_transmitter(&self) -> String {
        if self.cfg.message_transmitter_address == [0u8; 20] {
            SEPOLIA_TRANSMITTER.to_owned()
        } else {
            hex_encode_prefixed(&self.cfg.message_transmitter_address)
        }
    }

    fn build_sepolia_logs_payload(&self, from_block: &str, nonce_hex: &str) -> Value {
        let filter = json!({
            "address": self.sepolia_transmitter(),
            "fromBlock": from_block,
            "toBlock": "latest",
            "topics": [CCTP_V2_MESSAGE_RECEIVED_TOPIC, Value::Null, nonce_hex]
        });
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "eth_getLogs",
            "params": [filter]
        })
    }

    async fn fetch_sepolia_block_number(&self) -> Result<u64, String> {
        let payload = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "eth_blockNumber",
            "params": []
        });
        let body = self
            .send_with_retry(|| {
                self.http
                    .post(&self.cfg.sepolia_rpc_url)
                    .json(&payload)
                    .send()
            })
            .await?;
        let val: Value = serde_json::from_str(&body)
            .map_err(|e| format!("sepolia eth_blockNumber JSON: {e}"))?;
        let hex = val
            .get("result")
            .and_then(Value::as_str)
            .ok_or_else(|| "sepolia eth_blockNumber missing result".to_owned())?;
        u64::from_str_radix(hex.trim_start_matches("0x"), 16)
            .map_err(|e| format!("invalid sepolia blockNumber hex: {e}"))
    }

    async fn sepolia_block(&self, tag: &str) -> Result<(u64, String), String> {
        let payload =
            json!({"jsonrpc":"2.0","id":1,"method":"eth_getBlockByNumber","params":[tag, false]});
        let url = self.cfg.sepolia_rpc_url.clone();
        let body = self
            .send_with_retry(|| self.http.post(&url).json(&payload).send())
            .await?;
        let v: Value = serde_json::from_str(&body).map_err(|e| format!("sepolia JSON: {e}"))?;
        block_ref(&v["result"], "number", "hash").ok_or_else(|| format!("sepolia block {tag}"))
    }

    /// The finalized mint for this message with its block, or `None` while it is not proven.
    async fn query_sepolia_receive_log(
        &self,
        src_domain: u32,
        dst_domain: u32,
        att: &AttestationReceipt,
    ) -> Result<Option<(ReceiveMessageLog, u64, String)>, String> {
        if self.cfg.sepolia_rpc_url.trim().is_empty() {
            return Ok(None);
        }
        let nonce_hex = hex_encode_prefixed(&att.nonce);
        let logs_payload = self.build_sepolia_logs_payload("0x0", &nonce_hex);
        let logs_body = self
            .send_with_retry(|| {
                self.http
                    .post(&self.cfg.sepolia_rpc_url)
                    .json(&logs_payload)
                    .send()
            })
            .await?;
        let mut logs_val: Value =
            serde_json::from_str(&logs_body).map_err(|e| format!("sepolia getLogs JSON: {e}"))?;
        if logs_val.get("error").is_some() {
            if let Ok(tip) = self.fetch_sepolia_block_number().await {
                for span in [40_000u64, 5_000u64, 500u64] {
                    let bounded_from = format!("0x{:x}", tip.saturating_sub(span));
                    let bounded_payload =
                        self.build_sepolia_logs_payload(&bounded_from, &nonce_hex);
                    let bounded_body = self
                        .send_with_retry(|| {
                            self.http
                                .post(&self.cfg.sepolia_rpc_url)
                                .json(&bounded_payload)
                                .send()
                        })
                        .await?;
                    logs_val = serde_json::from_str(&bounded_body)
                        .map_err(|e| format!("sepolia bounded getLogs JSON: {e}"))?;
                    if logs_val.get("error").is_none() {
                        break;
                    }
                }
            }
        }
        let Some(logs) = logs_val.get("result").and_then(Value::as_array) else {
            return Ok(None);
        };
        // The filter is only a request: check the emitter and topics of what came back.
        let transmitter = self.sepolia_transmitter();
        let mut received = logs.iter().filter(|l| {
            is_event(l, &transmitter, CCTP_V2_MESSAGE_RECEIVED_TOPIC)
                && l.pointer("/topics/2")
                    .and_then(Value::as_str)
                    .is_some_and(|n| n.eq_ignore_ascii_case(&nonce_hex))
        });
        let (Some(first_log), None) = (received.next(), received.next()) else {
            return Ok(None);
        };
        let dst_tx_hash = first_log
            .get("transactionHash")
            .and_then(Value::as_str)
            .ok_or_else(|| "sepolia MessageReceived log missing transactionHash".to_owned())?
            .to_owned();

        let rcpt_payload = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "eth_getTransactionReceipt",
            "params": [&dst_tx_hash]
        });
        let rcpt_body = self
            .send_with_retry(|| {
                self.http
                    .post(&self.cfg.sepolia_rpc_url)
                    .json(&rcpt_payload)
                    .send()
            })
            .await?;
        let rcpt_val: Value = serde_json::from_str(&rcpt_body)
            .map_err(|e| format!("sepolia getTransactionReceipt JSON: {e}"))?;
        let Some(rcpt) = rcpt_val.get("result").filter(|v| !v.is_null()) else {
            return Ok(None);
        };
        if rcpt.get("status").and_then(Value::as_str) != Some("0x1") {
            return Ok(None);
        }
        let (height, block_hash) = block_ref(rcpt, "blockNumber", "blockHash")
            .ok_or("destination receipt missing block reference")?;
        let (finalized_head, _) = self.sepolia_block("finalized").await?;
        let (_, canonical) = self.sepolia_block(&format!("0x{height:x}")).await?;
        if !evm_block_finalized(height, &block_hash, finalized_head, &canonical) {
            return Ok(None);
        }

        // Caller of receiveMessage is indexed topic[1] of the MessageReceived log.
        let observed_caller = first_log
            .pointer("/topics/1")
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase)
            .ok_or_else(|| "MessageReceived log missing caller topic".to_owned())?;

        // Exactly one USDC mint by the pinned TokenMessenger; two in one tx cannot be told apart.
        let mut mints = rcpt
            .get("logs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|l| {
                is_event(l, SEPOLIA_MESSENGER, CCTP_V2_MINT_AND_WITHDRAW_TOPIC)
                    && l.pointer("/topics/2")
                        .and_then(Value::as_str)
                        .and_then(parse_topic_evm_address)
                        .is_some_and(|t| t == SEPOLIA_USDC_ERC20)
            });
        let (Some(mint), None) = (mints.next(), mints.next()) else {
            return Err("destination receipt has no single TokenMessenger mint".to_owned());
        };
        let beneficiary = mint
            .pointer("/topics/1")
            .and_then(Value::as_str)
            .and_then(parse_topic_evm_address)
            .ok_or("MintAndWithdraw missing recipient")?;
        let (received, fee) = mint
            .get("data")
            .and_then(Value::as_str)
            .and_then(parse_two_u256_words)
            .ok_or("MintAndWithdraw missing amount and fee")?;
        let burned = received.checked_add(fee).ok_or("mint+fee overflow")?;

        Ok(Some((
            ReceiveMessageLog {
                tx_id: dst_tx_hash.clone(),
                tx_hash: dst_tx_hash,
                source_domain: src_domain,
                destination_domain: dst_domain,
                nonce: att.nonce,
                beneficiary,
                burned_amount: burned.to_string(),
                amount_received: received.to_string(),
                fee_executed: fee.to_string(),
                finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
                forwarder: observed_caller,
                outcome: Outcome::Confirmed,
            },
            height,
            block_hash,
        )))
    }

    /// Attested message bytes of a Stellar burn, `None` until Circle has signed it.
    pub async fn fetch_stellar_burn_message(&self, tx_hash: &str) -> Option<(Vec<u8>, Vec<u8>)> {
        let hash = tx_hash.trim_start_matches("0x");
        self.fetch_burn_message(STELLAR_TESTNET_DOMAIN, hash).await
    }

    /// The same for a Sepolia burn; Iris wants the `0x` prefix there.
    pub async fn fetch_sepolia_burn_message(&self, tx_hash: &str) -> Option<(Vec<u8>, Vec<u8>)> {
        self.fetch_burn_message(SEPOLIA_DOMAIN, tx_hash).await
    }

    async fn fetch_burn_message(&self, domain: u32, hash: &str) -> Option<(Vec<u8>, Vec<u8>)> {
        let base = self.cfg.iris_base_url.trim_end_matches('/');
        let url = format!("{base}/v2/messages/{domain}?transactionHash={hash}");
        let body = self
            .send_with_retry(|| self.http.get(&url).send())
            .await
            .ok()?;
        let att = parse_attestation_fixture_json(&body).ok()?;
        extract_iris_bytes_for_nonce(&body, &hex_encode_prefixed(&att.nonce))
    }

    pub async fn observe_live(&self, tx: &ChainTransaction) -> Result<Vec<RailFact>, String> {
        let (src_domain, route, dst_domain, src_network, fee_asset) = match tx.network {
            NetworkId::StellarTestnet => (
                STELLAR_TESTNET_DOMAIN,
                RouteId::CctpStellarSepoliaUsdcV1,
                SEPOLIA_DOMAIN,
                NetworkId::StellarTestnet,
                STELLAR_NATIVE_ASSET_ID,
            ),
            NetworkId::Eip15511155111 => (
                SEPOLIA_DOMAIN,
                RouteId::CctpSepoliaStellarUsdcV1,
                STELLAR_TESTNET_DOMAIN,
                NetworkId::Eip15511155111,
                SEPOLIA_NATIVE_ASSET_ID,
            ),
        };
        let base = self.cfg.iris_base_url.trim_end_matches('/');
        let iris_tx_hash = if src_domain == STELLAR_TESTNET_DOMAIN {
            tx.tx_hash.trim_start_matches("0x")
        } else {
            tx.tx_hash.as_str()
        };
        let url = format!("{base}/v2/messages/{src_domain}?transactionHash={iris_tx_hash}");
        let body = self.send_with_retry(|| self.http.get(&url).send()).await?;
        let att = parse_attestation_fixture_json(&body)?;
        let expected_nonce = hex_encode_prefixed(&att.nonce);
        // Bind the attestation to the exact message bytes before any receipt is trusted.
        let (raw_msg, _) = extract_iris_bytes_for_nonce(&body, &expected_nonce)
            .ok_or("Iris message bytes missing or attestation shorter than 65 bytes")?;
        let bound = bind_attestation_to_message(&att, &raw_msg).map_err(|e| format!("{e:?}"))?;
        validate_message_route(&route, &bound).map_err(|e| format!("{e:?}"))?;
        let facts = |outcome| {
            vec![
                RailFact::Source(ChainTransaction {
                    network: src_network.clone(),
                    result: Outcome::Confirmed,
                    fee_asset: fee_asset.to_owned(),
                    ..tx.clone()
                }),
                RailFact::Message(
                    ProviderMessage {
                        id: format!("cctp-msg-{expected_nonce}"),
                        org_id: tx.org_id.clone(),
                        intent_id: tx.id.clone(),
                        route: route.clone(),
                        source_tx_id: tx.id.clone(),
                        message_key: expected_nonce.clone(),
                        payload_hash: hex_encode_prefixed(&att.message_hash),
                        outcome,
                    },
                    extract_attestation_metadata(&att),
                ),
            ]
        };

        // Inbound Sepolia -> Stellar destination events live on Soroban RPC, never in Sepolia
        // logs, so that direction stays pending here.
        let bound_to_intent = if src_domain == STELLAR_TESTNET_DOMAIN {
            self.matches_expected_burn(&tx.id, &bound)
        } else {
            None
        };
        if bound_to_intent == Some(false) {
            let mut f = facts(Outcome::Failed);
            f.push(RailFact::Dispute(Incident {
                id: format!("cctp-inc-{}", tx.id),
                org_id: tx.org_id.clone(),
                treasury_id: tx.org_id.clone(),
                code: "CCTP_INTENT_MISMATCH".to_owned(),
                evidence_id: tx.tx_hash.clone(),
                opened_at: tx.observed_at.clone(),
                closed: false,
            }));
            return Ok(f);
        }

        if let (Some(true), Some((recv, height, block_hash))) = (
            bound_to_intent,
            if bound_to_intent == Some(true) {
                self.query_sepolia_receive_log(src_domain, dst_domain, &att)
                    .await?
            } else {
                None
            },
        ) {
            // Unreadable burn evidence must never pass: fall through to the Pending facts below.
            if let Some((burn_balance, residual)) = self.read_burn_evidence(&tx.id).await {
                let ctx = CircleObservationContext {
                    org_id: tx.org_id.clone(),
                    treasury_id: tx.org_id.clone(),
                    intent_id: tx.id.clone(),
                    route,
                    source_tx_id: tx.id.clone(),
                    source_tx_hash: tx.tx_hash.clone(),
                    source_height: tx.height.clone(),
                    source_block_hash: tx.block_hash.clone(),
                    source_fee: tx.fee.clone(),
                    message_id: format!("cctp-msg-{expected_nonce}"),
                    receipt_id: format!("cctp-rcpt-{}", tx.id),
                    incident_id: format!("cctp-inc-{}", tx.id),
                    expected_beneficiary: hex_encode_prefixed(&self.cfg.vault_address),
                    expected_burned_amount: bound.body.amount.to_string(),
                    // The signed destinationCaller is the vault, whoever relayed the transaction.
                    expected_forwarder: hex_encode_prefixed(&bound.destination_caller),
                    max_fee: bound.body.max_fee.to_string(),
                    observed_at: tx.observed_at.clone(),
                    burn_balance: Some(burn_balance),
                    residual_allowance: Some(residual),
                };
                let mut facts = observe_circle(&ctx, &att, &recv).facts;
                insert_destination_tx(&mut facts, tx, &recv.tx_hash, height, &block_hash);
                return Ok(facts);
            }
        }

        let contested = self
            .pre_burn
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|(id, e)| id == &tx.id && *e == PreBurn::Contested);
        Ok(facts(if contested {
            Outcome::Unknown
        } else {
            Outcome::Pending
        }))
    }
}

impl RailV1 for LiveCircleRail {
    async fn capabilities(&self) -> Result<Vec<RouteCapability>, DomainError> {
        self.fetch_capabilities_live()
            .await
            .map_err(|_| DomainError::Unavailable)
    }

    async fn quote(&self, req: QuoteRequest) -> Result<Quote, DomainError> {
        self.quote_live(&req)
            .await
            .map_err(|_| DomainError::Unavailable)
    }

    async fn prepare(&self, intent: BoundIntent) -> Result<Prepared, DomainError> {
        if self.cfg.vault_address == [0u8; 20] || self.cfg.reference_deposit_address == [0u8; 20] {
            return Err(DomainError::Unavailable);
        }
        self.ensure_route_usable(&RouteId::CctpStellarSepoliaUsdcV1)
            .await?;
        let now = now_unix_secs();
        let preparation_id = derive_uuid_from_parts(
            "cctp:prepare",
            &[
                &intent.epoch,
                &intent.nonce,
                intent.treasury.as_bytes(),
                intent.proposer.as_bytes(),
            ],
            now,
        );
        let cfg = OutboundBurnConfig {
            preparation_id,
            treasury: intent.treasury.clone(),
            operator: intent.proposer.clone(),
            stellar_messenger: STELLAR_MESSENGER.to_owned(),
            stellar_usdc_sac: STELLAR_USDC_SAC.to_owned(),
            source_domain: STELLAR_TESTNET_DOMAIN,
            destination_domain: SEPOLIA_DOMAIN,
            min_finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
            vault: self.cfg.vault_address,
            reference_deposit: self.cfg.reference_deposit_address,
            expires_at: format_unix_rfc3339(now + 120),
        };
        let recorded = self.burns.lock().unwrap_or_else(|e| e.into_inner()).clone();
        prepare_burn_once(&intent, &cfg, now, &recorded)
            .map(|b| b.prepared)
            .map_err(|_| DomainError::Unavailable)
    }

    async fn observe(&self, tx: ChainTransaction) -> Result<Vec<RailFact>, DomainError> {
        self.observe_live(&tx)
            .await
            .map_err(|_| DomainError::Unavailable)
    }
}

impl FundingV1 for LiveCircleRail {
    async fn prepare_funding(&self, quote: Quote) -> Result<Prepared, DomainError> {
        if self.cfg.epoch == [0u8; 32] {
            return Err(DomainError::Unavailable);
        }
        self.ensure_route_usable(&quote.route).await?;
        let org = parse_uuid_bytes(&quote.org_id).map_err(|_| DomainError::Unavailable)?;
        let snapshot_bytes =
            parse_hex32_bytes(&quote.snapshot).map_err(|_| DomainError::Unavailable)?;
        let now = now_unix_secs();
        let mut nonce_preimage = Vec::with_capacity(quote.id.len() + 40);
        nonce_preimage.extend_from_slice(quote.id.as_bytes());
        nonce_preimage.extend_from_slice(&snapshot_bytes);
        nonce_preimage.extend_from_slice(&now.to_be_bytes());
        let nonce = sha256(&nonce_preimage);
        let allowance_preparation_id = derive_uuid_from_parts(
            "cctp:allowance",
            &[quote.id.as_bytes(), &snapshot_bytes],
            now,
        );
        let params = PrepareFundingParams {
            preparation_id: quote.id.clone(),
            allowance_preparation_id,
            epoch: self.cfg.epoch,
            org,
            source_eoa: quote.beneficiary.clone(),
            nonce,
            current_allowance: 0,
            sepolia_messenger: SEPOLIA_MESSENGER.to_owned(),
            stellar_forwarder: crate::message::STELLAR_FORWARDER.to_owned(),
            min_finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
            now_unix: now,
            expires_at: quote.expires_at.clone(),
        };
        prepare_funding(&quote, &params)
            .map(|b| b.deposit_prepared)
            .map_err(|_| DomainError::Unavailable)
    }
}

impl LiveCircleRail {
    pub fn prepare_mint_with_bytes(
        &self,
        message: &ProviderMessage,
        raw_message: Vec<u8>,
        attestation: Vec<u8>,
        relayer: &str,
    ) -> Result<Prepared, String> {
        if self.cfg.vault_address == [0u8; 20] || self.cfg.treasury_b32 == [0u8; 32] {
            return Err("vault_address and treasury_b32 must be configured".to_owned());
        }
        let _ = parse_evm_address(relayer).map_err(|e| format!("invalid relayer: {e:?}"))?;
        let now = now_unix_secs();
        let expected_reference_deposit = (self.cfg.reference_deposit_address != [0u8; 20])
            .then_some(self.cfg.reference_deposit_address);
        let params = PrepareMintParams {
            preparation_id: message.id.clone(),
            relayer: relayer.to_owned(),
            raw_message,
            attestation,
            target: MintTarget::OutboundSepoliaVault {
                vault: self.cfg.vault_address,
                expected_treasury: self.cfg.treasury_b32,
                expected_reference_deposit,
            },
            expires_at: format_unix_rfc3339(now + 120),
        };
        prepare_mint(message, &params)
            .map(|m| m.prepared)
            .map_err(|e| format!("prepare_mint failed: {e:?}"))
    }
}

impl MintV1 for LiveCircleRail {
    async fn prepare_mint(&self, message: ProviderMessage) -> Result<Prepared, DomainError> {
        if self.cfg.relayer_address == [0u8; 20]
            || self.cfg.iris_base_url.trim().is_empty()
            || self.cfg.vault_address == [0u8; 20]
            || self.cfg.treasury_b32 == [0u8; 32]
        {
            return Err(DomainError::Unavailable);
        }
        let src_domain = match message.route {
            RouteId::CctpStellarSepoliaUsdcV1 => STELLAR_TESTNET_DOMAIN,
            RouteId::CctpSepoliaStellarUsdcV1 => SEPOLIA_DOMAIN,
            _ => return Err(DomainError::Unavailable),
        };
        let base = self.cfg.iris_base_url.trim_end_matches('/');
        let tx_param = message.source_tx_id.trim();
        let clean_hash = if src_domain == STELLAR_TESTNET_DOMAIN {
            tx_param.trim_start_matches("0x")
        } else {
            tx_param
        };
        let is_hex_hash = {
            let body = clean_hash.trim_start_matches("0x");
            body.len() == 64 && body.bytes().all(|b| b.is_ascii_hexdigit())
        };
        if !is_hex_hash {
            return Err(DomainError::Unavailable);
        }
        let url = format!("{base}/v2/messages/{src_domain}?transactionHash={clean_hash}");
        let body = self
            .send_with_retry(|| self.http.get(&url).send())
            .await
            .map_err(|_| DomainError::Unavailable)?;
        let (raw_message, attestation) = extract_iris_bytes_for_nonce(&body, &message.message_key)
            .ok_or(DomainError::Unavailable)?;
        let relayer = hex_encode_prefixed(&self.cfg.relayer_address);
        self.prepare_mint_with_bytes(&message, raw_message, attestation, &relayer)
            .map_err(|_| DomainError::Unavailable)
    }
}

fn sc_address(strkey: &str) -> Result<ScAddress, String> {
    let b = decode_stellar_strkey(strkey, None).map_err(|e| format!("{e:?}"))?;
    Ok(match strkey.as_bytes()[0] {
        b'G' => ScAddress::Account(AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(b)))),
        _ => ScAddress::Contract(ContractId(Hash(b))),
    })
}

/// (vault, reference deposit) held in bytes 28..68 of a rail `config` value. `None` when unset.
fn vault_from_config(config: &[u8]) -> Option<([u8; 20], [u8; 20])> {
    let vault: [u8; 20] = config.get(28..48)?.try_into().ok()?;
    let deposit: [u8; 20] = config.get(48..68)?.try_into().ok()?;
    (vault != [0; 20] && deposit != [0; 20]).then_some((vault, deposit))
}

/// The Sepolia (vault, reference deposit) pair of a treasury's own CCTP rail. A vault serves one
/// treasury, so this, not a process-wide setting, is the truth. `Ok(None)` = the chain names none
/// (the caller may use its configured pair); `Err` = the chain could not be read, so do not guess.
pub async fn treasury_vault(
    soroban_rpc_url: &str,
    treasury: &str,
    timeout: Duration,
) -> Result<Option<([u8; 20], [u8; 20])>, String> {
    let url = soroban_rpc_url.trim();
    if url.is_empty() {
        return Ok(None);
    }
    let Ok(treasury) = decode_stellar_strkey(treasury, None) else {
        return Ok(None);
    };
    let http = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|_| "http client build failed".to_owned())?;
    let view = async |contract: [u8; 32], func: &str| -> Result<Option<ScVal>, String> {
        let envelope = simulate_envelope(contract, func, Vec::new())?;
        let body: Value = http
            .post(url)
            .json(&json!({"jsonrpc":"2.0","id":1,"method":"simulateTransaction","params":{"transaction": envelope}}))
            .send()
            .await
            .map_err(|_| format!("{func}: soroban rpc unreachable"))?
            .json()
            .await
            .map_err(|_| format!("{func}: soroban rpc returned invalid json"))?;
        let result = body
            .get("result")
            .ok_or_else(|| format!("{func}: soroban rpc returned no result"))?;
        Ok(result
            .pointer("/results/0/xdr")
            .and_then(Value::as_str)
            .and_then(|x| ScVal::from_xdr_base64(x, Limits::none()).ok()))
    };
    let Some(ScVal::Map(Some(rails))) = view(treasury, "rails").await? else {
        return Ok(None);
    };
    let Some(rail) = rails.0.iter().find_map(|e| match (&e.key, &e.val) {
        (ScVal::Symbol(k), ScVal::Address(ScAddress::Contract(id)))
            if k.0.as_slice() == b"cctp" =>
        {
            Some(id.0 .0)
        }
        _ => None,
    }) else {
        return Ok(None);
    };
    let Some(ScVal::Bytes(config)) = view(rail, "config").await? else {
        return Ok(None);
    };
    Ok(vault_from_config(config.0.as_slice()))
}

#[cfg(test)]
mod vault_config_tests {
    use super::vault_from_config;

    #[test]
    fn reads_vault_and_deposit_from_rail_config_offsets() {
        let mut config = vec![0u8; 196];
        config[28..48].copy_from_slice(&[0xaa; 20]);
        config[48..68].copy_from_slice(&[0xbb; 20]);
        assert_eq!(vault_from_config(&config), Some(([0xaa; 20], [0xbb; 20])));
        config[48..68].fill(0);
        assert_eq!(vault_from_config(&config), None);
        assert_eq!(vault_from_config(&config[..60]), None);
    }
}

/// Unsigned single-op invoke envelope; simulateTransaction needs no signature or real sequence.
fn simulate_envelope(contract: [u8; 32], func: &str, args: Vec<ScVal>) -> Result<String, String> {
    let e = |x: stellar_xdr::curr::Error| format!("xdr: {x}");
    let op = Operation {
        source_account: None,
        body: OperationBody::InvokeHostFunction(InvokeHostFunctionOp {
            host_function: HostFunction::InvokeContract(InvokeContractArgs {
                contract_address: ScAddress::Contract(ContractId(Hash(contract))),
                function_name: ScSymbol(func.try_into().map_err(e)?),
                args: args.try_into().map_err(e)?,
            }),
            auth: Default::default(),
        }),
    };
    let tx = Transaction {
        source_account: MuxedAccount::Ed25519(Uint256([0u8; 32])),
        fee: 100,
        seq_num: SequenceNumber(0),
        cond: Preconditions::None,
        memo: Memo::None,
        operations: vec![op].try_into().map_err(e)?,
        ext: TransactionExt::V0,
    };
    TransactionEnvelope::Tx(TransactionV1Envelope {
        tx,
        signatures: Default::default(),
    })
    .to_xdr_base64(Limits::none())
    .map_err(e)
}

fn is_missing_trustline(body: &str) -> bool {
    serde_json::from_str::<Value>(body).is_ok_and(|v| {
        v.pointer("/result/error")
            .and_then(Value::as_str)
            // #13 is the SAC's TrustlineMissingError. RPCs may omit the diagnostic text.
            .is_some_and(|e| e.contains("Error(Contract, #13)"))
    })
}

fn parse_simulated_u64(body: &str) -> Result<u64, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("soroban JSON: {e}"))?;
    let r = v.get("result").ok_or("simulate: no result")?;
    if r.get("error").is_some() {
        return Err("simulate: error result".to_owned());
    }
    let xdr = r
        .pointer("/results/0/xdr")
        .and_then(Value::as_str)
        .ok_or("simulate: no result xdr")?;
    match ScVal::from_xdr_base64(xdr, Limits::none()).map_err(|e| format!("xdr: {e}"))? {
        ScVal::I128(Int128Parts { hi: 0, lo }) => Ok(lo),
        _ => Err("simulate: result is not a non-negative u64 i128".to_owned()),
    }
}

fn decode_hex_bytes(raw: &str) -> Result<Vec<u8>, String> {
    let hex = raw
        .strip_prefix("0x")
        .or_else(|| raw.strip_prefix("0X"))
        .ok_or_else(|| "missing 0x prefix".to_owned())?;
    if hex.is_empty() || hex.len() % 2 != 0 {
        return Err("invalid hex length".to_owned());
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

fn parse_hex32_bytes(raw: &str) -> Result<[u8; 32], String> {
    let bytes = decode_hex_bytes(raw)?;
    if bytes.len() != 32 {
        return Err("expected 32 hex bytes".to_owned());
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    Ok(out)
}

fn parse_uuid_bytes(raw: &str) -> Result<[u8; 16], String> {
    let hex: String = raw.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 {
        return Err("invalid uuid length".to_owned());
    }
    let mut out = [0u8; 16];
    for (idx, chunk) in out.iter_mut().enumerate() {
        *chunk = u8::from_str_radix(&hex[idx * 2..idx * 2 + 2], 16)
            .map_err(|_| "invalid uuid hex".to_owned())?;
    }
    Ok(out)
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

fn parse_topic_evm_address(topic_hex: &str) -> Option<String> {
    let raw = decode_hex_bytes(topic_hex).ok()?;
    if raw.len() != 32 {
        return None;
    }
    Some(hex_encode_prefixed(&raw[12..32]))
}

fn parse_two_u256_words(data_hex: &str) -> Option<(u128, u128)> {
    let raw = decode_hex_bytes(data_hex).ok()?;
    if raw.len() < 64 {
        return None;
    }
    let a = u128::from_be_bytes(raw[16..32].try_into().ok()?);
    let b = u128::from_be_bytes(raw[48..64].try_into().ok()?);
    Some((a, b))
}

/// `log` was emitted by `emitter` with `topic0`.
fn is_event(log: &Value, emitter: &str, topic0: &str) -> bool {
    let is = |ptr: &str, want: &str| {
        log.pointer(ptr)
            .and_then(Value::as_str)
            .is_some_and(|v| v.eq_ignore_ascii_case(want))
    };
    is("/address", emitter) && is("/topics/0", topic0)
}

fn block_ref(v: &Value, number: &str, hash: &str) -> Option<(u64, String)> {
    let n = v.get(number)?.as_str()?.strip_prefix("0x")?;
    Some((
        u64::from_str_radix(n, 16).ok()?,
        v.get(hash)?.as_str()?.to_owned(),
    ))
}

fn extract_iris_bytes_for_nonce(body: &str, message_key: &str) -> Option<(Vec<u8>, Vec<u8>)> {
    let v: Value = serde_json::from_str(body).ok()?;
    let target = v
        .get("messages")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter().find(|m| {
                m.get("eventNonce")
                    .and_then(Value::as_str)
                    .is_some_and(|n| n.eq_ignore_ascii_case(message_key))
            })
        })
        .unwrap_or(&v);
    let msg_hex = target.get("message").and_then(Value::as_str)?;
    let att_hex = target.get("attestation").and_then(Value::as_str)?;
    let raw_msg = decode_hex_bytes(msg_hex).ok()?;
    let att_bytes = decode_hex_bytes(att_hex).ok()?;
    if raw_msg.is_empty() || att_bytes.len() < 65 {
        return None;
    }
    Some((raw_msg, att_bytes))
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
    let (year, month, day) = civil_from_days(days as i64);
    format!("{year:04}-{month:02}-{day:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn http_json(status: &str, extra: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
    }

    async fn spawn_mock_http(responses: Vec<String>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            for body in responses {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 4096];
                let _ = sock.read(&mut buf).await;
                let _ = sock.write_all(body.as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        });
        format!("http://{addr}")
    }

    const VAULT: [u8; 20] = [0xcd; 20];
    const REFERENCE: [u8; 20] = [0xab; 20];
    const TREASURY: [u8; 32] = [0x33; 32];
    const DIGEST: [u8; 32] = [0x77; 32];
    const BENEFICIARY: [u8; 20] = [0x66; 20];
    const TX_ID: &str = "00000000-0000-4000-8000-000000000010";

    /// Genuine treasury burn: 2.5 USDC, vault as recipient and destinationCaller, ORB1 hook.
    fn burn_message(nonce: u128) -> crate::message::CctpV2Message {
        use crate::message::{
            evm_to_bytes32, sepolia_messenger_b32, stellar_messenger_b32, stellar_usdc_sac_b32,
            BurnBody, CctpV2Message, Orb1Hook,
        };
        let mut n = [0u8; 32];
        n[16..].copy_from_slice(&nonce.to_be_bytes());
        let hook = Orb1Hook {
            digest: DIGEST,
            beneficiary: BENEFICIARY,
            reference_deposit: REFERENCE,
            minimum: 2_490_000,
        };
        let body = BurnBody {
            version: 1,
            burn_token: stellar_usdc_sac_b32().unwrap(),
            mint_recipient: evm_to_bytes32(VAULT),
            amount: 2_500_000,
            message_sender: TREASURY,
            max_fee: 5_000,
            fee_executed: 2_500,
            expiration_block: 0,
            hook_data: hook.encode().unwrap().to_vec(),
        };
        CctpV2Message {
            version: 1,
            source_domain: STELLAR_TESTNET_DOMAIN,
            destination_domain: SEPOLIA_DOMAIN,
            nonce: n,
            sender: stellar_messenger_b32().unwrap(),
            recipient: sepolia_messenger_b32().unwrap(),
            destination_caller: evm_to_bytes32(VAULT),
            min_finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
            finality_threshold_executed: STANDARD_MIN_FINALITY_THRESHOLD,
            message_body: body.encode().unwrap(),
            body,
        }
    }

    /// Real v2 burn message plus a 65-byte attestation so observe_live binding runs on true bytes.
    fn iris_message(nonce: u128) -> (String, String) {
        encoded(&burn_message(nonce))
    }

    fn encoded(msg: &crate::message::CctpV2Message) -> (String, String) {
        (
            hex_encode_prefixed(&crate::message::encode_v2(msg).unwrap()),
            format!("0x{}", "ab".repeat(65)),
        )
    }

    #[tokio::test]
    async fn f03_observe_live_rejects_event_nonce_not_bound_to_message_bytes() {
        let (msg, att) = iris_message(88);
        // eventNonce says 99 but the signed message bytes carry nonce 88.
        let body = serde_json::json!({
            "messages": [{
                "status": "complete",
                "eventNonce": format!("0x{:064x}", 99u128),
                "message": msg,
                "attestation": att,
                "decodedMessage": {"decodedMessageBody": {
                    "amount": "2500000", "maxFee": "5000",
                    "mintRecipient": format!("0x{}", "00".repeat(12) + &"cd".repeat(20))
                }}
            }]
        })
        .to_string();
        let iris_url = spawn_mock_http(vec![http_json(
            "200 OK",
            "Content-Type: application/json\r\n",
            &body,
        )])
        .await;
        let rail = LiveCircleRail::new(CctpRpcConfig {
            iris_base_url: iris_url,
            vault_address: [0xcd; 20],
            retry_delays: vec![Duration::from_millis(5)],
            ..CctpRpcConfig::default()
        })
        .unwrap();
        let err = rail
            .observe_live(&ChainTransaction {
                id: "00000000-0000-4000-8000-000000000010".to_owned(),
                org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
                network: NetworkId::StellarTestnet,
                tx_hash: format!("0x{}", "1".repeat(64)),
                height: "100".to_owned(),
                block_hash: format!("0x{}", "2".repeat(64)),
                result: Outcome::Confirmed,
                fee_asset: STELLAR_NATIVE_ASSET_ID.to_owned(),
                fee: "1000".to_owned(),
                observed_at: "2026-12-17T00:00:00Z".to_owned(),
            })
            .await
            .unwrap_err();
        assert!(err.contains("InvalidProof"), "{err}");
    }

    #[tokio::test]
    async fn live_circle_rail_retries_on_429_quotes_and_checks_capabilities() {
        let iris = spawn_mock_http(vec![
            http_json("429 Too Many Requests", "Retry-After: 0\r\n", "wait"),
            http_json(
                "200 OK",
                "Content-Type: application/json\r\n",
                "[{\"minimumFee\":1000}]",
            ),
            http_json(
                "200 OK",
                "Content-Type: application/json\r\n",
                "[{\"minimumFee\":1000}]",
            ),
            http_json(
                "200 OK",
                "Content-Type: application/json\r\n",
                "[{\"minimumFee\":1000}]",
            ),
        ])
        .await;
        let soroban = spawn_mock_http(vec![
            http_json(
                "200 OK",
                "Content-Type: application/json\r\n",
                "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"status\":\"healthy\"}}",
            ),
            http_json(
                "200 OK",
                "Content-Type: application/json\r\n",
                "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"status\":\"healthy\"}}",
            ),
        ])
        .await;
        let sepolia = spawn_mock_http(vec![
            http_json(
                "200 OK",
                "Content-Type: application/json\r\n",
                "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":\"0xaa36a7\"}",
            ),
            http_json(
                "200 OK",
                "Content-Type: application/json\r\n",
                "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":\"0xaa36a7\"}",
            ),
        ])
        .await;

        let rail = LiveCircleRail::new(CctpRpcConfig {
            iris_base_url: iris,
            soroban_rpc_url: soroban,
            sepolia_rpc_url: sepolia,
            timeout: Duration::from_secs(5),
            retry_delays: vec![Duration::from_millis(5)],
            ..CctpRpcConfig::default()
        })
        .unwrap();

        let quote = rail
            .quote(QuoteRequest {
                treasury_id: "00000000-0000-4000-8000-000000000001".to_owned(),
                account_id: "00000000-0000-4000-8000-000000000001".to_owned(),
                route: RouteId::CctpStellarSepoliaUsdcV1,
                asset: STELLAR_USDC_ASSET_ID.to_owned(),
                gross: "10000000".to_owned(),
                beneficiary: "0x1212121212121212121212121212121212121212".to_owned(),
                action: Action::ReferenceDeposit,
            })
            .await
            .expect("live cctp quote after retry");
        assert_eq!(quote.fee, "10000");

        let caps = rail.capabilities().await.expect("live capabilities");
        assert_eq!(caps.len(), 2);
        assert!(caps[0].available);
    }

    #[tokio::test]
    async fn live_circle_rail_observe_pending_when_sepolia_log_absent_and_fails_on_missing_amount()
    {
        let vault = VAULT;
        let nonce = format!("0x{:064x}", 77u128);
        let iris_missing_amount = serde_json::json!({
            "messages": [{
                "status": "complete",
                "eventNonce": nonce,
                "message": "0x00000001",
                "attestation": "0xaabbccdd"
            }]
        })
        .to_string();
        let (msg77, att77) = iris_message(77);
        let iris_with_amount = serde_json::json!({
            "messages": [{
                "status": "complete",
                "eventNonce": nonce,
                "message": msg77,
                "attestation": att77,
                "decodedMessage": {
                    "decodedMessageBody": {
                        "amount": "2500000",
                        "maxFee": "5000",
                        "mintRecipient": format!("0x000000000000000000000000{}", vault.iter().map(|b| format!("{b:02x}")).collect::<String>())
                    }
                }
            }]
        })
        .to_string();
        let sepolia_empty_logs = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": []
        })
        .to_string();

        let iris_url = spawn_mock_http(vec![
            http_json(
                "200 OK",
                "Content-Type: application/json\r\n",
                &iris_missing_amount,
            ),
            http_json(
                "200 OK",
                "Content-Type: application/json\r\n",
                &iris_with_amount,
            ),
        ])
        .await;
        let sepolia_url = spawn_mock_http(vec![http_json(
            "200 OK",
            "Content-Type: application/json\r\n",
            &sepolia_empty_logs,
        )])
        .await;

        let rail = LiveCircleRail::new(CctpRpcConfig {
            iris_base_url: iris_url,
            sepolia_rpc_url: sepolia_url,
            vault_address: vault,
            reference_deposit_address: REFERENCE,
            retry_delays: vec![Duration::from_millis(5)],
            ..CctpRpcConfig::default()
        })
        .unwrap();

        rail.expect_burn(TX_ID, genuine().expected.unwrap());
        let tx = ChainTransaction {
            id: "00000000-0000-4000-8000-000000000010".to_owned(),
            org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            network: NetworkId::StellarTestnet,
            tx_hash: format!("0x{}", "1".repeat(64)),
            height: "100".to_owned(),
            block_hash: format!("0x{}", "2".repeat(64)),
            result: Outcome::Confirmed,
            fee_asset: STELLAR_NATIVE_ASSET_ID.to_owned(),
            fee: "1000".to_owned(),
            observed_at: "2026-12-17T00:00:00Z".to_owned(),
        };

        assert!(matches!(
            rail.observe(tx.clone()).await,
            Err(DomainError::Unavailable)
        ));

        let facts = rail
            .observe(tx)
            .await
            .expect("pending observation succeeds");
        assert_eq!(facts.len(), 2);
        match &facts[1] {
            RailFact::Message(msg, _) => assert_eq!(msg.outcome, Outcome::Pending),
            other => panic!("unexpected fact: {other:?}"),
        }
    }

    fn sim(n: u128) -> String {
        let xdr = ScVal::I128(Int128Parts {
            hi: 0,
            lo: n as u64,
        })
        .to_xdr_base64(Limits::none())
        .unwrap();
        let body = json!({"jsonrpc":"2.0","id":1,"result":{"results":[{"xdr": xdr}]}}).to_string();
        http_json("200 OK", "Content-Type: application/json\r\n", &body)
    }

    fn is_credit(f: &[RailFact]) -> bool {
        f.iter().any(|f| matches!(f, RailFact::Credit(_)))
    }

    fn message_outcome(f: &[RailFact]) -> Outcome {
        f.iter()
            .find_map(|f| match f {
                RailFact::Message(m, _) => Some(m.outcome.clone()),
                _ => None,
            })
            .expect("message fact")
    }

    /// What Sepolia reports for the mint; defaults describe a genuine, finalized one.
    #[derive(Clone)]
    struct Mint {
        msg: crate::message::CctpV2Message,
        transmitter: String,
        messenger: String,
        finalized: u64,
        canonical: String,
        expected: Option<ExpectedBurn>,
        vault: [u8; 20],
    }

    fn genuine() -> Mint {
        Mint {
            msg: burn_message(88),
            transmitter: SEPOLIA_TRANSMITTER.to_owned(),
            messenger: SEPOLIA_MESSENGER.to_owned(),
            finalized: 0x20,
            canonical: format!("0x{}", "ee".repeat(32)),
            expected: Some(ExpectedBurn {
                treasury: TREASURY,
                digest: DIGEST,
                beneficiary: BENEFICIARY,
                gross: 25_000_000,
            }),
            vault: VAULT,
        }
    }

    /// Sepolia mint is confirmed; `snapshot` is the recorded pre-burn balance (7-decimal Stellar
    /// units), `soroban` the mock RPC replies.
    async fn observe_confirmed(snapshot: Option<u64>, soroban: Vec<String>) -> Vec<RailFact> {
        let ev = snapshot.map(|balance| PreBurn::Snapshot {
            burner: STELLAR_MESSENGER.to_owned(),
            balance,
        });
        observe_with(ev, soroban).await
    }

    async fn observe_with(snapshot: Option<PreBurn>, soroban: Vec<String>) -> Vec<RailFact> {
        observe_mint(genuine(), snapshot, soroban)
            .await
            .expect("observation should succeed")
    }

    /// `mint` seen by an observer whose burn evidence is good: 50 -> 25 USDC-7dp, allowance cleared.
    async fn observe_good_burn(mint: Mint) -> Result<Vec<RailFact>, DomainError> {
        let ev = PreBurn::Snapshot {
            burner: STELLAR_MESSENGER.to_owned(),
            balance: 50_000_000,
        };
        observe_mint(mint, Some(ev), vec![sim(25_000_000), sim(0)]).await
    }

    async fn observe_mint(
        mint: Mint,
        snapshot: Option<PreBurn>,
        soroban: Vec<String>,
    ) -> Result<Vec<RailFact>, DomainError> {
        let ok = |v: &Value| {
            http_json(
                "200 OK",
                "Content-Type: application/json\r\n",
                &v.to_string(),
            )
        };
        let topic = |a: &str| format!("0x{}{}", "00".repeat(12), a.trim_start_matches("0x"));
        let vault_topic = topic(&hex_encode_prefixed(&VAULT));
        let nonce = format!("0x{:064x}", 88u128);
        let dst_tx = format!("0x{}", "9".repeat(64));
        let (msg88, att88) = encoded(&mint.msg);
        let iris_body = json!({"messages": [{
            "status": "complete",
            "eventNonce": nonce,
            "message": msg88,
            "attestation": att88
        }]});
        let received = json!({
            "address": mint.transmitter,
            "transactionHash": dst_tx,
            "topics": [
                CCTP_V2_MESSAGE_RECEIVED_TOPIC,
                vault_topic,
                nonce,
                format!("0x{:064x}", 2000u128)
            ],
            "data": "0x"
        });
        let logs_resp = json!({"jsonrpc": "2.0", "id": 1, "result": [received]});
        let receipt_resp = json!({"jsonrpc": "2.0", "id": 1, "result": {
            "status": "0x1",
            "blockNumber": "0x10",
            "blockHash": format!("0x{}", "ee".repeat(32)),
            "logs": [received, {
                "address": mint.messenger,
                "topics": [
                    CCTP_V2_MINT_AND_WITHDRAW_TOPIC,
                    vault_topic,
                    topic(SEPOLIA_USDC_ERC20)
                ],
                "data": format!("0x{:064x}{:064x}", 2_497_500u128, 2_500u128)
            }]
        }});
        let block = |n: u64, h: &str| json!({"jsonrpc": "2.0", "id": 1, "result": {"number": format!("0x{n:x}"), "hash": h}});
        let rail = LiveCircleRail::new(CctpRpcConfig {
            iris_base_url: spawn_mock_http(vec![ok(&iris_body)]).await,
            sepolia_rpc_url: spawn_mock_http(vec![
                ok(&logs_resp),
                ok(&receipt_resp),
                ok(&block(mint.finalized, &format!("0x{}", "aa".repeat(32)))),
                ok(&block(0x10, &mint.canonical)),
            ])
            .await,
            soroban_rpc_url: spawn_mock_http(soroban).await,
            vault_address: mint.vault,
            reference_deposit_address: REFERENCE,
            retry_delays: vec![Duration::from_millis(5)],
            ..CctpRpcConfig::default()
        })
        .unwrap();
        if let Some(ev) = snapshot {
            rail.load_pre_burn(TX_ID, ev);
        }
        if let Some(e) = mint.expected {
            rail.expect_burn(TX_ID, e);
        }
        rail.observe(ChainTransaction {
            id: TX_ID.to_owned(),
            org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            network: NetworkId::StellarTestnet,
            tx_hash: format!("0x{}", "3".repeat(64)),
            height: "101".to_owned(),
            block_hash: format!("0x{}", "4".repeat(64)),
            result: Outcome::Confirmed,
            fee_asset: STELLAR_NATIVE_ASSET_ID.to_owned(),
            fee: "1000".to_owned(),
            observed_at: "2026-12-17T00:00:00Z".to_owned(),
        })
        .await
    }

    fn dispute(f: &[RailFact]) -> Option<&str> {
        f.iter().find_map(|f| match f {
            RailFact::Dispute(i) => Some(i.code.as_str()),
            _ => None,
        })
    }

    #[tokio::test]
    async fn live_circle_rail_observe_confirmed_from_sepolia_logs_and_rejects_unconfigured_mint() {
        // gross 2.5 USDC in 7-decimal Stellar units, allowance cleared, relayed through the vault.
        let facts = observe_confirmed(Some(50_000_000), vec![sim(25_000_000), sim(0)]).await;
        assert!(facts.iter().any(|f| matches!(
            f,
            RailFact::Credit(rcpt) if rcpt.actual == "2497500" && rcpt.fee == "2500"
        )));

        let unconfigured = LiveCircleRail::new(CctpRpcConfig::default()).unwrap();
        let dummy_msg = ProviderMessage {
            id: "msg-1".to_owned(),
            org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            intent_id: "00000000-0000-4000-8000-000000000002".to_owned(),
            route: RouteId::CctpStellarSepoliaUsdcV1,
            source_tx_id: "tx-1".to_owned(),
            message_key: format!("0x{:064x}", 88u128),
            payload_hash: format!("0x{}", "5".repeat(64)),
            outcome: Outcome::Confirmed,
        };
        assert!(matches!(
            unconfigured.prepare_mint(dummy_msg).await,
            Err(DomainError::Unavailable)
        ));
    }

    #[test]
    fn only_a_missing_trustline_reads_as_zero() {
        let err = |e: &str| serde_json::json!({"result": {"error": e}}).to_string();
        assert!(is_missing_trustline(&err(
            "HostError: Error(Contract, #13) ... trustline entry is missing for account"
        )));
        // testnet RPC reply without diagnostic events
        assert!(is_missing_trustline(&err(
            "HostError: Error(Contract, #13)"
        )));
        assert!(!is_missing_trustline(&err(
            "HostError: Error(Contract, #6)"
        )));
        assert!(!is_missing_trustline(&err(
            "HostError: Error(Value, InvalidInput)"
        )));
        assert!(!is_missing_trustline(r#"{"result":{"results":[]}}"#));
    }

    #[tokio::test]
    async fn burn_evidence_unreadable_stays_pending_never_credits() {
        // no snapshot, stale/absent read (RPC error), garbage xdr: each must not complete.
        let err = http_json(
            "200 OK",
            "",
            r#"{"jsonrpc":"2.0","id":1,"result":{"error":"boom"}}"#,
        );
        assert!(!is_credit(
            &observe_confirmed(None, vec![sim(25_000_000), sim(0)]).await
        ));
        let f = observe_confirmed(Some(50_000_000), vec![err.clone(), err]).await;
        assert!(!is_credit(&f));
        assert_eq!(message_outcome(&f), Outcome::Pending);
        let bad = http_json(
            "200 OK",
            "",
            r#"{"jsonrpc":"2.0","id":1,"result":{"results":[{"xdr":"AAAA"}]}}"#,
        );
        let f = observe_confirmed(Some(50_000_000), vec![bad.clone(), bad]).await;
        assert_eq!(message_outcome(&f), Outcome::Pending);
        // allowance read missing after a good balance read.
        let f = observe_confirmed(Some(50_000_000), vec![sim(25_000_000)]).await;
        assert_eq!(message_outcome(&f), Outcome::Pending);
    }

    #[tokio::test]
    async fn burn_evidence_rejects_residual_allowance_and_wrong_delta() {
        let f = observe_confirmed(Some(50_000_000), vec![sim(25_000_000), sim(1)]).await;
        assert!(!is_credit(&f));
        assert_eq!(message_outcome(&f), Outcome::Failed);
        // balance did not drop by gross (stale after-read equal to before).
        let f = observe_confirmed(Some(50_000_000), vec![sim(50_000_000), sim(0)]).await;
        assert!(!is_credit(&f));
        assert_eq!(message_outcome(&f), Outcome::Failed);
    }

    #[tokio::test]
    async fn contested_pre_burn_is_unknown_never_credit() {
        // Matching delta would pass, but an intervening outflow makes the delta meaningless.
        let f = observe_with(Some(PreBurn::Contested), vec![sim(25_000_000), sim(0)]).await;
        assert!(!is_credit(&f));
        assert_eq!(message_outcome(&f), Outcome::Unknown);
    }

    #[tokio::test]
    async fn foreign_emitters_and_unfinalized_mints_never_credit() {
        let f = observe_good_burn(genuine()).await.unwrap();
        assert!(is_credit(&f), "{f:?}");
        // The destination transaction is reported as observed, with its real hash and block.
        assert!(f.iter().any(|f| matches!(f, RailFact::Source(t)
            if t.network == NetworkId::Eip15511155111
                && t.tx_hash == format!("0x{}", "9".repeat(64))
                && t.height == "16"
                && t.block_hash == format!("0x{}", "ee".repeat(32)))));
        assert!(f.iter().any(|f| matches!(f, RailFact::Credit(r)
            if r.tx_id == format!("0x{}", "9".repeat(64)))));

        let foreign = format!("0x{}", "bad0".repeat(10));
        type Change = fn(&mut Mint, &str);
        let cases: [(&str, Change); 4] = [
            ("transmitter", |m, x| m.transmitter = x.to_owned()),
            ("messenger", |m, x| m.messenger = x.to_owned()),
            ("not finalized", |m, _| m.finalized = 0x0f),
            ("reorged", |m, _| {
                m.canonical = format!("0x{}", "dd".repeat(32))
            }),
        ];
        for (name, change) in cases {
            let mut m = genuine();
            change(&mut m, &foreign);
            // Unproven, not refuted: an error (retried) or a pending message, never a dispute.
            if let Ok(f) = observe_good_burn(m).await {
                assert!(!is_credit(&f), "{name}: {f:?}");
                assert_eq!(dispute(&f), None, "{name}");
                assert_eq!(message_outcome(&f), Outcome::Pending, "{name}");
            }
        }
    }

    #[tokio::test]
    async fn burn_not_matching_the_stored_intent_is_disputed() {
        type Change = fn(&mut Mint);
        let cases: [(&str, Change); 6] = [
            ("digest", |m| m.expected.as_mut().unwrap().digest = [1; 32]),
            ("beneficiary", |m| {
                m.expected.as_mut().unwrap().beneficiary = [1; 20]
            }),
            ("gross", |m| m.expected.as_mut().unwrap().gross = 2_500_000),
            ("treasury", |m| {
                m.expected.as_mut().unwrap().treasury = [1; 32]
            }),
            ("caller", |m| m.msg.destination_caller = [0; 32]),
            ("recipient", |m| m.vault = [1; 20]),
        ];
        for (name, change) in cases {
            let mut m = genuine();
            change(&mut m);
            let f = observe_good_burn(m).await.unwrap();
            assert!(!is_credit(&f), "{name}");
            assert_eq!(dispute(&f), Some("CCTP_INTENT_MISMATCH"), "{name}");
        }
        // Without the intent or the pinned vault nothing can be compared: pending, not credited.
        for change in [(|m| m.expected = None) as Change, |m| m.vault = [0; 20]] {
            let mut m = genuine();
            change(&mut m);
            let f = observe_good_burn(m).await.unwrap();
            assert!(!is_credit(&f));
            assert_eq!(dispute(&f), None);
            assert_eq!(message_outcome(&f), Outcome::Pending);
        }
    }
}
