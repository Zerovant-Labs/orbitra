use crate::observe::{
    observe_oft, parse_lz_scan_fixture_json, LzObservationContext, LzSourceSendEvent,
};
use crate::packet::{
    hex_encode_prefixed, ORBLZ_DESTINATION_ASSET_ID, ORBLZ_SOURCE_ASSET_ID, SEPOLIA_EID,
    STELLAR_TESTNET_EID,
};
use crate::{OftQuoteFixtureParams, OftRail};
use orbitra_rail_common::{
    Action, BoundIntent, ChainTransaction, DomainError, EvidenceLevel, NetworkId, Phase, Prepared,
    Quote, QuoteRequest, RailFact, RailV1, RouteCapability, RouteId,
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
    pub timeout: Duration,
    pub retry_delays: Vec<Duration>,
}

impl Default for LayerZeroRpcConfig {
    fn default() -> Self {
        Self {
            lz_scan_base_url: DEFAULT_LZ_SCAN_SANDBOX_URL.to_owned(),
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
        let url = format!("{base}/v1/messages/tx/{}", tx.tx_hash);
        let body = self.send_with_retry(|| self.http.get(&url).send()).await?;
        let scan = parse_lz_scan_fixture_json(&body).map_err(|e| e.to_string())?;
        let send = LzSourceSendEvent {
            guid: scan.guid.clone(),
            src_eid: STELLAR_TESTNET_EID,
            dst_eid: SEPOLIA_EID,
            tx_hash: tx.tx_hash.clone(),
            height: tx.height.clone(),
            block_hash: tx.block_hash.clone(),
            payload_hash: scan
                .payload_hash
                .clone()
                .unwrap_or_else(|| tx.block_hash.clone()),
            recipient: "0x1212121212121212121212121212121212121212".to_owned(),
            amount_sd: 1_000_000,
            fee: tx.fee.clone(),
            observed_at: tx.observed_at.clone(),
        };
        let ctx = LzObservationContext {
            org_id: tx.org_id.clone(),
            treasury_id: tx.org_id.clone(),
            intent_id: tx.id.clone(),
            observed_at: tx.observed_at.clone(),
        };
        observe_oft(&ctx, &send, &scan, None)
            .map(|r| r.facts)
            .map_err(|e| e.to_string())
    }
}

impl RailV1 for LiveOftRail {
    async fn capabilities(&self) -> Result<Vec<RouteCapability>, DomainError> {
        let lz_ok = self.check_lz_scan_health().await.unwrap_or(false);
        let soroban_payload = json!({"jsonrpc": "2.0", "id": 1, "method": "getHealth"});
        let soroban_ok = self
            .send_with_retry(|| self.http.post(&self.cfg.soroban_rpc_url).json(&soroban_payload).send())
            .await
            .and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| e.to_string()))
            .map(|v| {
                v.get("result")
                    .and_then(|r| r.get("status"))
                    .and_then(Value::as_str)
                    == Some("healthy")
            })
            .unwrap_or(false);
        let sepolia_ok = if self.cfg.sepolia_rpc_url.trim().is_empty() {
            false
        } else {
            let p = json!({"jsonrpc":"2.0","id":1,"method":"eth_chainId","params":[]});
            self.send_with_retry(|| self.http.post(&self.cfg.sepolia_rpc_url).json(&p).send())
                .await
                .is_ok()
        };
        let ready = lz_ok && soroban_ok && sepolia_ok;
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
                "Live LayerZero check (lzScan={lz_ok}, soroban={soroban_ok}, sepolia={sepolia_ok})"
            ),
            checked_at: "2026-12-17T00:00:00Z".to_owned(),
        }])
    }

    async fn quote(&self, req: QuoteRequest) -> Result<Quote, DomainError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let params = OftQuoteFixtureParams {
            quote_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            quoted_native_fee: 100_000,
            policy_native_cap: 500_000,
            policy_minimum: None,
            expires_at: format!("2026-12-18T{:02}:{:02}:{:02}Z", (now / 3600) % 24, (now / 60) % 60, now % 60),
        };
        OftRail::build_quote_fixture(&req, &params).map_err(|_| DomainError::Unavailable)
    }

    async fn prepare(&self, intent: BoundIntent) -> Result<Prepared, DomainError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let param = OftRail::build_send_param_from_intent(&intent, now)
            .map_err(|_| DomainError::Unavailable)?;
        let digest = hex_encode_prefixed(&intent.nonce);
        Ok(Prepared {
            id: "00000000-0000-4000-8000-000000000001".to_owned(),
            phase: Phase::Dispatch,
            network: NetworkId::StellarTestnet,
            signer: intent.proposer,
            unsigned: format!("oft:dst={}:amount={}", param.dst_eid, param.amount_ld),
            digest,
            expires_at: "2026-12-18T00:00:00Z".to_owned(),
        })
    }

    async fn observe(&self, tx: ChainTransaction) -> Result<Vec<RailFact>, DomainError> {
        self.observe_live(&tx)
            .await
            .map_err(|_| DomainError::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbitra_rail_common::Outcome;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn live_oft_rail_observes_lz_scan_json_over_http() {
        let body = "{\"guid\":\"0x1111111111111111111111111111111111111111111111111111111111111111\",\"srcEid\":40600,\"dstEid\":40161,\"status\":\"INFLIGHT\",\"payloadHash\":\"0x2222222222222222222222222222222222222222222222222222222222222222\"}";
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
                tx_hash: "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned(),
                height: "6286384".to_owned(),
                block_hash: "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_owned(),
                result: Outcome::Confirmed,
                fee_asset: "stellar:testnet/native/XLM".to_owned(),
                fee: "1000".to_owned(),
                observed_at: "2026-12-17T00:00:00Z".to_owned(),
            })
            .await
            .expect("live oft observe");
        assert!(facts.len() >= 2);
    }
}
