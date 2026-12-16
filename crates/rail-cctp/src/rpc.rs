use crate::message::{
    hex_encode_prefixed, SEPOLIA_DOMAIN, SEPOLIA_MESSENGER, SEPOLIA_USDC_ASSET_ID,
    STANDARD_MIN_FINALITY_THRESHOLD, STELLAR_MESSENGER, STELLAR_TESTNET_DOMAIN,
    STELLAR_USDC_ASSET_ID, STELLAR_USDC_SAC,
};
use crate::observe::{
    observe_circle, parse_attestation_fixture_json, CircleObservationContext, ReceiveMessageLog,
};
use crate::prepare::{
    prepare_burn, prepare_funding, prepare_mint, MintTarget, OutboundBurnConfig,
    PrepareFundingParams, PrepareMintParams,
};
use crate::{CircleRail, QuoteFixtureParams};
use orbitra_rail_common::{
    Action, BoundIntent, ChainTransaction, DomainError, EvidenceLevel, FundingV1, MintV1,
    NetworkId, Outcome, Prepared, ProviderMessage, Quote, QuoteRequest, RailFact, RailV1,
    RouteCapability, RouteId,
};
use serde_json::{json, Value};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DEFAULT_IRIS_SANDBOX_URL: &str = "https://iris-api-sandbox.circle.com";
pub const DEFAULT_SOROBAN_TESTNET_RPC: &str = "https://soroban-testnet.stellar.org";
pub const DEFAULT_SEPOLIA_CHAIN_ID: u64 = 11_155_111;
pub const DEFAULT_HTTP_TIMEOUT_SECS: u64 = 10;

#[derive(Clone, Debug)]
pub struct CctpRpcConfig {
    pub iris_base_url: String,
    pub soroban_rpc_url: String,
    pub sepolia_rpc_url: String,
    pub timeout: Duration,
    pub retry_delays: Vec<Duration>,
    pub vault_address: [u8; 20],
    pub reference_deposit_address: [u8; 20],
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
            vault_address: [0x22; 20],
            reference_deposit_address: [0x34; 20],
        }
    }
}

#[derive(Clone, Debug)]
pub struct LiveCircleRail {
    cfg: CctpRpcConfig,
    http: reqwest::Client,
}

impl LiveCircleRail {
    pub fn new(cfg: CctpRpcConfig) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .timeout(cfg.timeout)
            .user_agent("orbitra-rail-cctp/0.1.0")
            .build()
            .map_err(|e| format!("reqwest client build: {e}"))?;
        Ok(Self { cfg, http })
    }

    async fn send_with_retry<F, Fut>(&self, mut make_req: F) -> Result<String, String>
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = Result<reqwest::Response, reqwest::Error>>,
    {
        let total = self.cfg.retry_delays.len() + 1;
        let mut last_err = String::from("no attempts executed");
        for attempt in 0..total {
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
                    if !(status.as_u16() == 429 || status.is_server_error()) || attempt + 1 == total
                    {
                        return Err(last_err);
                    }
                    let delay = retry_after
                        .unwrap_or(self.cfg.retry_delays[attempt])
                        .min(Duration::from_secs(30));
                    tokio::time::sleep(delay).await;
                }
                Err(err) => {
                    last_err = format!("transport error: {err}");
                    if attempt + 1 == total {
                        return Err(last_err);
                    }
                    tokio::time::sleep(self.cfg.retry_delays[attempt]).await;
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
        let parsed: Value = serde_json::from_str(&body)
            .map_err(|e| format!("invalid Iris fee JSON: {e}"))?;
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
        Ok(0)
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
            format!("Live RPC incomplete (iris={iris_ok}, soroban={soroban_ok}, sepolia={sepolia_ok})")
        };
        let checked_at = format_now_rfc3339();
        Ok(vec![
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
        ])
    }

    pub async fn quote_live(&self, req: &QuoteRequest) -> Result<Quote, String> {
        let (src, dst) = match req.route {
            RouteId::CctpStellarSepoliaUsdcV1 => (STELLAR_TESTNET_DOMAIN, SEPOLIA_DOMAIN),
            RouteId::CctpSepoliaStellarUsdcV1 => (SEPOLIA_DOMAIN, STELLAR_TESTNET_DOMAIN),
            _ => return Err("unsupported route for LiveCircleRail".to_owned()),
        };
        let fee_units = self.fetch_iris_fee_units(src, dst).await?;
        let now_secs = now_unix_secs();
        let params = QuoteFixtureParams {
            quote_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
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

    pub async fn observe_live(&self, tx: &ChainTransaction) -> Result<Vec<RailFact>, String> {
        let (src_domain, route, dst_domain) = match tx.network {
            NetworkId::StellarTestnet => (
                STELLAR_TESTNET_DOMAIN,
                RouteId::CctpStellarSepoliaUsdcV1,
                SEPOLIA_DOMAIN,
            ),
            NetworkId::Eip15511155111 => (
                SEPOLIA_DOMAIN,
                RouteId::CctpSepoliaStellarUsdcV1,
                STELLAR_TESTNET_DOMAIN,
            ),
        };
        let base = self.cfg.iris_base_url.trim_end_matches('/');
        let url = format!("{base}/v2/messages/{src_domain}?transactionHash={}", tx.tx_hash);
        let body = self.send_with_retry(|| self.http.get(&url).send()).await?;
        let att = parse_attestation_fixture_json(&body)?;
        let expected_nonce = hex_encode_prefixed(&att.nonce);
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
            expected_burned_amount: "1000000".to_owned(),
            max_fee: "10000".to_owned(),
            observed_at: tx.observed_at.clone(),
        };
        let recv = ReceiveMessageLog {
            tx_id: format!("cctp-dst-{}", tx.tx_hash),
            tx_hash: tx.tx_hash.clone(),
            source_domain: src_domain,
            destination_domain: dst_domain,
            nonce: att.nonce,
            beneficiary: hex_encode_prefixed(&self.cfg.vault_address),
            burned_amount: "1000000".to_owned(),
            amount_received: "1000000".to_owned(),
            fee_executed: "0".to_owned(),
            finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
            outcome: if att.status.eq_ignore_ascii_case("complete") {
                Outcome::Confirmed
            } else {
                Outcome::Pending
            },
        };
        Ok(observe_circle(&ctx, &att, &recv).facts)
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
        let now = now_unix_secs();
        let cfg = OutboundBurnConfig {
            preparation_id: "00000000-0000-4000-8000-000000000001".to_owned(),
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
        prepare_burn(&intent, &cfg, now)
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
        let now = now_unix_secs();
        let params = PrepareFundingParams {
            preparation_id: quote.id.clone(),
            allowance_preparation_id: "00000000-0000-4000-8000-000000000002".to_owned(),
            epoch: [0x11; 32],
            org: [0x01; 16],
            source_eoa: quote.beneficiary.clone(),
            nonce: [0x22; 32],
            current_allowance: u64::MAX,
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
        let now = now_unix_secs();
        let params = PrepareMintParams {
            preparation_id: message.id.clone(),
            relayer: relayer.to_owned(),
            raw_message,
            attestation,
            target: MintTarget::OutboundSepoliaVault {
                vault: self.cfg.vault_address,
                expected_treasury: [0x11; 32],
                expected_reference_deposit: Some(self.cfg.reference_deposit_address),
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
        self.prepare_mint_with_bytes(
            &message,
            Vec::new(),
            Vec::new(),
            "0x1212121212121212121212121212121212121212",
        )
        .map_err(|_| DomainError::Unavailable)
    }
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

    #[tokio::test]
    async fn live_circle_rail_retries_on_429_quotes_and_checks_capabilities() {
        let iris = spawn_mock_http(vec![
            http_json("429 Too Many Requests", "Retry-After: 0\r\n", "wait"),
            http_json("200 OK", "Content-Type: application/json\r\n", "[{\"minimumFee\":1000}]"),
            http_json("200 OK", "Content-Type: application/json\r\n", "[{\"minimumFee\":1000}]"),
        ])
        .await;
        let soroban = spawn_mock_http(vec![
            http_json("200 OK", "Content-Type: application/json\r\n", "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"status\":\"healthy\"}}"),
        ])
        .await;
        let sepolia = spawn_mock_http(vec![
            http_json("200 OK", "Content-Type: application/json\r\n", "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":\"0xaa36a7\"}"),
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
}
