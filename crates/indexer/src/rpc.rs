use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

pub const DEFAULT_SOROBAN_RPC_URL: &str = "https://soroban-testnet.stellar.org";
pub const DEFAULT_IRIS_SANDBOX_URL: &str = "https://iris-api-sandbox.circle.com";
pub const DEFAULT_LZ_SCAN_URL: &str = "https://scan-testnet.layerzero-api.com";
pub const DEFAULT_AXELARSCAN_URL: &str = "https://testnet.api.axelarscan.io";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SorobanLedgerStatus {
    pub sequence: u64,
    pub protocol_version: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DualFinalizedBlock {
    pub number: u64,
    pub hash: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EndpointProbeResult {
    pub name: String,
    pub url: String,
    pub reachable: bool,
    pub status: Option<u16>,
    pub detail: String,
}

#[derive(Clone, Debug)]
pub struct RpcPollerConfig {
    pub soroban_rpc_url: String,
    pub sepolia_rpc_primary: String,
    pub sepolia_rpc_secondary: String,
    pub timeout: Duration,
    pub retry_delays: Vec<Duration>,
}

impl Default for RpcPollerConfig {
    fn default() -> Self {
        Self {
            soroban_rpc_url: DEFAULT_SOROBAN_RPC_URL.to_owned(),
            sepolia_rpc_primary: String::new(),
            sepolia_rpc_secondary: String::new(),
            timeout: Duration::from_secs(10),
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
pub struct RpcPoller {
    cfg: RpcPollerConfig,
    http: reqwest::Client,
}

impl RpcPoller {
    pub fn new(cfg: RpcPollerConfig) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .timeout(cfg.timeout)
            .user_agent("orbitra-indexer/0.1.0")
            .build()
            .map_err(|e| format!("reqwest client build: {e}"))?;
        Ok(Self { cfg, http })
    }

    async fn post_json_with_retry(&self, url: &str, payload: &Value) -> Result<Value, String> {
        let total = self.cfg.retry_delays.len() + 1;
        let mut last_err = String::from("no attempts");
        for attempt in 0..total {
            match self.http.post(url).json(payload).send().await {
                Ok(resp) => {
                    let status = resp.status();
                    let retry_after = resp
                        .headers()
                        .get(reqwest::header::RETRY_AFTER)
                        .and_then(|h| h.to_str().ok())
                        .and_then(|s| s.trim().parse::<u64>().ok())
                        .map(Duration::from_secs);
                    let text = resp.text().await.unwrap_or_default();
                    if status.is_success() {
                        return serde_json::from_str(&text)
                            .map_err(|e| format!("invalid JSON response: {e}"));
                    }
                    last_err = format!("http {status}: {text}");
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

    pub async fn soroban_latest_ledger(&self) -> Result<SorobanLedgerStatus, String> {
        let health = self
            .post_json_with_retry(
                &self.cfg.soroban_rpc_url,
                &json!({"jsonrpc":"2.0","id":1,"method":"getHealth"}),
            )
            .await?;
        if health
            .get("result")
            .and_then(|r| r.get("status"))
            .and_then(Value::as_str)
            != Some("healthy")
        {
            return Err("soroban getHealth is not healthy".to_owned());
        }
        let latest = self
            .post_json_with_retry(
                &self.cfg.soroban_rpc_url,
                &json!({"jsonrpc":"2.0","id":2,"method":"getLatestLedger"}),
            )
            .await?;
        let res = latest
            .get("result")
            .ok_or_else(|| "missing getLatestLedger result".to_owned())?;
        Ok(SorobanLedgerStatus {
            sequence: res.get("sequence").and_then(Value::as_u64).unwrap_or(0),
            protocol_version: res
                .get("protocolVersion")
                .and_then(Value::as_u64)
                .unwrap_or(0),
        })
    }

    pub async fn soroban_get_events(
        &self,
        start_ledger: u64,
        contract_ids: &[&str],
    ) -> Result<Value, String> {
        self.post_json_with_retry(
            &self.cfg.soroban_rpc_url,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "getEvents",
                "params": {
                    "startLedger": start_ledger,
                    "filters": [{ "type": "contract", "contractIds": contract_ids }],
                    "pagination": { "limit": 50 }
                }
            }),
        )
        .await
    }

    pub async fn sepolia_verified_finalized_block(&self) -> Result<DualFinalizedBlock, String> {
        if self.cfg.sepolia_rpc_primary.trim().is_empty()
            || self.cfg.sepolia_rpc_secondary.trim().is_empty()
        {
            return Err("both primary and secondary Sepolia RPC URLs are required".to_owned());
        }
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "eth_getBlockByNumber",
            "params": ["finalized", false]
        });
        let a = self
            .post_json_with_retry(&self.cfg.sepolia_rpc_primary, &req)
            .await?;
        let b = self
            .post_json_with_retry(&self.cfg.sepolia_rpc_secondary, &req)
            .await?;
        let hash_a = a
            .get("result")
            .and_then(|r| r.get("hash"))
            .and_then(Value::as_str)
            .ok_or_else(|| "primary finalized hash missing".to_owned())?;
        let hash_b = b
            .get("result")
            .and_then(|r| r.get("hash"))
            .and_then(Value::as_str)
            .ok_or_else(|| "secondary finalized hash missing".to_owned())?;
        if !hash_a.eq_ignore_ascii_case(hash_b) {
            return Err(format!("FINALIZED_RPC_MISMATCH: {hash_a} vs {hash_b}"));
        }
        let num_hex = a
            .get("result")
            .and_then(|r| r.get("number"))
            .and_then(Value::as_str)
            .unwrap_or("0x0");
        let number = u64::from_str_radix(num_hex.trim_start_matches("0x"), 16).unwrap_or(0);
        Ok(DualFinalizedBlock {
            number,
            hash: hash_a.to_ascii_lowercase(),
        })
    }

    pub async fn probe_public_testnets(&self) -> Vec<EndpointProbeResult> {
        let mut results = Vec::new();

        // 1. Soroban Testnet RPC
        match self.soroban_latest_ledger().await {
            Ok(st) => results.push(EndpointProbeResult {
                name: "soroban-testnet".to_owned(),
                url: self.cfg.soroban_rpc_url.clone(),
                reachable: true,
                status: Some(200),
                detail: format!("ledger={} protocol={}", st.sequence, st.protocol_version),
            }),
            Err(e) => results.push(EndpointProbeResult {
                name: "soroban-testnet".to_owned(),
                url: self.cfg.soroban_rpc_url.clone(),
                reachable: false,
                status: None,
                detail: e,
            }),
        }

        // 2. Circle Iris Sandbox (read-only fee lookup)
        let iris_url = format!("{DEFAULT_IRIS_SANDBOX_URL}/v2/burn/USDC/fees/27/0");
        match self.http.get(&iris_url).send().await {
            Ok(r) => {
                let code = r.status().as_u16();
                let body = r.text().await.unwrap_or_default();
                results.push(EndpointProbeResult {
                    name: "circle-iris-sandbox".to_owned(),
                    url: iris_url,
                    reachable: code < 500,
                    status: Some(code),
                    detail: body.chars().take(120).collect(),
                });
            }
            Err(e) => results.push(EndpointProbeResult {
                name: "circle-iris-sandbox".to_owned(),
                url: iris_url,
                reachable: false,
                status: None,
                detail: e.to_string(),
            }),
        }

        // 3. LayerZero Scan Sandbox (read-only probe)
        let lz_url = format!("{DEFAULT_LZ_SCAN_URL}/v1/messages/tx/0x0000000000000000000000000000000000000000000000000000000000000000");
        match self.http.get(&lz_url).send().await {
            Ok(r) => {
                let code = r.status().as_u16();
                results.push(EndpointProbeResult {
                    name: "layerzero-scan-testnet".to_owned(),
                    url: lz_url,
                    reachable: code < 500,
                    status: Some(code),
                    detail: format!("http {code}"),
                });
            }
            Err(e) => results.push(EndpointProbeResult {
                name: "layerzero-scan-testnet".to_owned(),
                url: lz_url,
                reachable: false,
                status: None,
                detail: e.to_string(),
            }),
        }

        // 4. Axelarscan Testnet (read-only searchGMP query)
        let ax_url = format!("{DEFAULT_AXELARSCAN_URL}/gmp/searchGMP");
        match self
            .http
            .post(&ax_url)
            .json(&json!({"size": 1}))
            .send()
            .await
        {
            Ok(r) => {
                let code = r.status().as_u16();
                results.push(EndpointProbeResult {
                    name: "axelarscan-testnet".to_owned(),
                    url: ax_url,
                    reachable: code < 500,
                    status: Some(code),
                    detail: format!("http {code}"),
                });
            }
            Err(e) => results.push(EndpointProbeResult {
                name: "axelarscan-testnet".to_owned(),
                url: ax_url,
                reachable: false,
                status: None,
                detail: e.to_string(),
            }),
        }

        results
    }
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

    async fn spawn_mock(responses: Vec<String>) -> String {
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
    async fn soroban_ledger_retry_and_dual_sepolia_fork_agreement() {
        let soroban = spawn_mock(vec![
            http_json("503 Unavailable", "Retry-After: 0\r\n", "busy"),
            http_json("200 OK", "Content-Type: application/json\r\n", "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"status\":\"healthy\"}}"),
            http_json("200 OK", "Content-Type: application/json\r\n", "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"sequence\":6286400,\"protocolVersion\":25}}"),
        ])
        .await;
        let blk_a = "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"number\":\"0x6acfc0\",\"hash\":\"0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"}}";
        let blk_b = "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"number\":\"0x6acfc0\",\"hash\":\"0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\"}}";
        let sep_a = spawn_mock(vec![
            http_json("200 OK", "Content-Type: application/json\r\n", blk_a),
            http_json("200 OK", "Content-Type: application/json\r\n", blk_a),
        ])
        .await;
        let sep_b = spawn_mock(vec![
            http_json("200 OK", "Content-Type: application/json\r\n", blk_a),
            http_json("200 OK", "Content-Type: application/json\r\n", blk_b),
        ])
        .await;

        let poller = RpcPoller::new(RpcPollerConfig {
            soroban_rpc_url: soroban,
            sepolia_rpc_primary: sep_a,
            sepolia_rpc_secondary: sep_b,
            timeout: Duration::from_secs(5),
            retry_delays: vec![Duration::from_millis(5)],
        })
        .unwrap();

        let ledger = poller
            .soroban_latest_ledger()
            .await
            .expect("soroban ledger after 503 retry");
        assert_eq!(ledger.sequence, 6_286_400);
        assert_eq!(ledger.protocol_version, 25);

        let block = poller
            .sepolia_verified_finalized_block()
            .await
            .expect("dual RPC agreement");
        assert_eq!(block.number, 0x6acfc0);

        let mismatch = poller.sepolia_verified_finalized_block().await.unwrap_err();
        assert!(mismatch.contains("FINALIZED_RPC_MISMATCH"));
    }
}
