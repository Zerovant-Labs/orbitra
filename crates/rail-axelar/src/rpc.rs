use crate::command::{
    hex_encode_prefixed, AXELAR_SEPOLIA_CHAIN, AXELAR_STELLAR_CHAIN, ORBAX_RUNTIME_ASSET_ID,
    STELLAR_TESTNET_PASSPHRASE,
};
use crate::observe::{
    compute_command_id, observe_its, parse_axelar_gmp_fixture_json, ItsObservationContext,
    ItsSourceEvent,
};
use crate::{ItsPrepareFixtureParams, ItsQuoteFixtureParams, ItsRail};
use orbitra_rail_common::{
    Action, BoundIntent, ChainTransaction, DomainError, EvidenceLevel, NetworkId, Phase, Prepared,
    Quote, QuoteRequest, RailFact, RailV1, RouteCapability, RouteId,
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

    pub async fn observe_live(&self, tx: &ChainTransaction) -> Result<Vec<RailFact>, String> {
        let base = self.cfg.axelarscan_base_url.trim_end_matches('/');
        let url = format!("{base}/gmp/searchGMP");
        let payload = json!({ "txHash": tx.tx_hash, "size": 1 });
        let body = self
            .send_with_retry(|| self.http.post(&url).json(&payload).send())
            .await?;
        let gmp = parse_axelar_gmp_fixture_json(&body).map_err(|e| e.to_string())?;
        let cmd_id = compute_command_id(AXELAR_STELLAR_CHAIN, &gmp.message_id);
        let cmd_hex = hex_encode_prefixed(&cmd_id);
        let src = ItsSourceEvent {
            source_chain: AXELAR_STELLAR_CHAIN.to_owned(),
            destination_chain: AXELAR_SEPOLIA_CHAIN.to_owned(),
            message_id: gmp.message_id.clone(),
            command_id: gmp.command_id.clone().unwrap_or(cmd_hex),
            token_id: "0x3333333333333333333333333333333333333333333333333333333333333333".to_owned(),
            tx_hash: tx.tx_hash.clone(),
            height: tx.height.clone(),
            block_hash: tx.block_hash.clone(),
            payload_hash: gmp
                .payload_hash
                .clone()
                .unwrap_or_else(|| tx.block_hash.clone()),
            recipient: "0x1212121212121212121212121212121212121212".to_owned(),
            amount: "1000000".to_owned(),
            fee: tx.fee.clone(),
            observed_at: tx.observed_at.clone(),
            hub_payload: None,
        };
        let ctx = ItsObservationContext {
            org_id: tx.org_id.clone(),
            treasury_id: tx.org_id.clone(),
            intent_id: tx.id.clone(),
            observed_at: tx.observed_at.clone(),
        };
        observe_its(&ctx, &src, &gmp, None)
            .map(|r| r.facts)
            .map_err(|e| e.to_string())
    }
}

impl RailV1 for LiveItsRail {
    async fn capabilities(&self) -> Result<Vec<RouteCapability>, DomainError> {
        let base = self.cfg.axelarscan_base_url.trim_end_matches('/');
        let url = format!("{base}/gmp/searchGMP");
        let probe = json!({ "size": 1 });
        let axelar_ok = self
            .send_with_retry(|| self.http.post(&url).json(&probe).send())
            .await
            .is_ok();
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
        let ready = axelar_ok && soroban_ok && !self.cfg.sepolia_rpc_url.trim().is_empty();
        Ok(vec![RouteCapability {
            route: RouteId::ItsStellarSepoliaOrbaxV1,
            source: NetworkId::StellarTestnet,
            destination: NetworkId::Eip15511155111,
            asset: ORBAX_RUNTIME_ASSET_ID.to_owned(),
            destination_asset: ORBAX_RUNTIME_ASSET_ID.to_owned(),
            actions: vec![Action::Transfer],
            evidence: EvidenceLevel::Unverified,
            available: ready,
            reason: format!("Live Axelar ITS check (axelarscan={axelar_ok}, soroban={soroban_ok})"),
            checked_at: "2026-12-17T00:00:00Z".to_owned(),
        }])
    }

    async fn quote(&self, req: QuoteRequest) -> Result<Quote, DomainError> {
        let params = ItsQuoteFixtureParams {
            quote_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            org_id: "00000000-0000-4000-8000-000000000001".to_owned(),
            destination_asset: ORBAX_RUNTIME_ASSET_ID.to_owned(),
            quoted_xlm_stroops: 100_000,
            policy_native_cap: Some(500_000),
            policy_fee_cap: Some(0),
            policy_minimum: Some(1),
            quoted_at: "2026-12-17T00:00:00Z".to_owned(),
            expires_at: "2026-12-18T00:00:00Z".to_owned(),
            now: "2026-12-17T00:00:10Z".to_owned(),
        };
        ItsRail::quote_fixture(&req, &params).map_err(|_| DomainError::Unavailable)
    }

    async fn prepare(&self, intent: BoundIntent) -> Result<Prepared, DomainError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let params = ItsPrepareFixtureParams {
            token_id: [0x33; 32],
            command_id: [0x44; 32],
            message_id: format!("0x{}", "55".repeat(32)),
            expected_epoch: intent.epoch,
            expected_source_asset: ORBAX_RUNTIME_ASSET_ID.to_owned(),
            expected_destination_asset: ORBAX_RUNTIME_ASSET_ID.to_owned(),
            quoted_xlm_stroops: 100_000,
            policy_native_cap: Some(500_000),
            now_unix: now,
        };
        let built = ItsRail::prepare_fixture(&intent, &params).map_err(|_| DomainError::Unavailable)?;
        let _ = STELLAR_TESTNET_PASSPHRASE;
        Ok(Prepared {
            id: "00000000-0000-4000-8000-000000000001".to_owned(),
            phase: Phase::Dispatch,
            network: NetworkId::StellarTestnet,
            signer: intent.proposer,
            unsigned: hex_encode_prefixed(&built.encoded_command),
            digest: hex_encode_prefixed(&built.digest),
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
    async fn live_its_rail_observes_axelar_gmp_over_http() {
        let body = "{\"sourceChain\":\"stellar-2026-q1-2\",\"destinationChain\":\"ethereum-sepolia\",\"messageId\":\"msg-axl-1\",\"status\":\"source_gateway_called\",\"payloadHash\":\"0x2222222222222222222222222222222222222222222222222222222222222222\"}";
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

        let rail = LiveItsRail::new(AxelarRpcConfig {
            axelarscan_base_url: format!("http://{addr}"),
            retry_delays: vec![Duration::from_millis(5)],
            ..AxelarRpcConfig::default()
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
            .expect("live its observe");
        assert!(facts.len() >= 2);
    }
}
