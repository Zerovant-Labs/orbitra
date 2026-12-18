use crate::observe::{
    observe_oft, parse_lz_scan_fixture_json, LzObservationContext, LzSourceSendEvent,
};
use crate::packet::{
    hex_encode_prefixed, parse_evm_address, sha256, ORBLZ_DESTINATION_ASSET_ID,
    ORBLZ_SOURCE_ASSET_ID, SEPOLIA_EID, STELLAR_TESTNET_EID,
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
            policy_native_cap: 500_000,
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
        let url = format!("{base}/v1/messages/tx/{}", tx.tx_hash);
        let body = self.send_with_retry(|| self.http.get(&url).send()).await?;
        let scan = parse_lz_scan_fixture_json(&body).map_err(|e| e.to_string())?;
        let (recipient, amount_sd) = parse_lz_scan_oft_fields(&body)?;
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
            recipient,
            amount_sd,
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

    async fn fetch_soroban_native_fee(&self, gross: i128) -> Result<i128, String> {
        let rpc_url = self.cfg.soroban_rpc_url.trim();
        let oft_contract = self.cfg.oft_contract.trim();
        if rpc_url.is_empty() || oft_contract.is_empty() || self.cfg.dst_eid == 0 {
            return Err("layerzero soroban rpc or oft_contract not configured".to_owned());
        }
        let payload = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "simulateTransaction",
            "params": {
                "contract": oft_contract,
                "endpoint": self.cfg.stellar_endpoint.trim(),
                "function": "quote_send",
                "dstEid": self.cfg.dst_eid,
                "amount": gross.to_string(),
            }
        });
        let body = self
            .send_with_retry(|| self.http.post(rpc_url).json(&payload).send())
            .await?;
        let val: Value =
            serde_json::from_str(&body).map_err(|e| format!("soroban quote JSON: {e}"))?;
        let fee_raw = val
            .get("result")
            .and_then(|r| {
                r.get("quotedNativeFee")
                    .or_else(|| r.get("nativeFee"))
                    .or_else(|| r.get("fee"))
            })
            .ok_or_else(|| {
                "missing quotedNativeFee in soroban simulateTransaction response".to_owned()
            })?;
        let fee = if let Some(u) = fee_raw.as_u64() {
            i128::from(u)
        } else if let Some(s) = fee_raw.as_str() {
            s.trim()
                .parse::<i128>()
                .map_err(|_| "invalid nativeFee string".to_owned())?
        } else {
            return Err("unsupported nativeFee type".to_owned());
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
            .fetch_soroban_native_fee(gross)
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

fn parse_lz_scan_oft_fields(body: &str) -> Result<(String, u64), String> {
    let val: Value =
        serde_json::from_str(body).map_err(|e| format!("invalid LZ Scan JSON: {e}"))?;
    let recipient = val
        .get("recipient")
        .and_then(Value::as_str)
        .or_else(|| {
            val.get("destination")
                .and_then(|d| d.get("address").or_else(|| d.get("recipient")))
                .and_then(Value::as_str)
        })
        .ok_or_else(|| "missing recipient in LZ Scan payload".to_owned())?;
    let _ = parse_evm_address(recipient).map_err(|e| format!("invalid recipient: {e:?}"))?;

    let amt_val = val
        .get("amountSd")
        .or_else(|| val.get("amount_sd"))
        .or_else(|| val.get("amount"))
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
}
