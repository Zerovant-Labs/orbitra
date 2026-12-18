use crate::command::{
    hex_encode_prefixed, parse_canonical_amount, parse_evm_address, parse_hex32, sha256,
    AXELAR_SEPOLIA_CHAIN, AXELAR_STELLAR_CHAIN, ORBAX_RUNTIME_ASSET_ID, QUOTE_VALID_SECONDS,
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
    pub its_gateway: String,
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
            token_id: [0u8; 32],
            org_id: String::new(),
            policy_native_cap: 500_000,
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
        let gmp = parse_axelar_gmp_fixture_json(&body).map_err(|e| e.to_string())?;
        let (token_id, recipient, amount) = parse_axelar_its_fields(&body)?;
        let cmd_id = compute_command_id(AXELAR_STELLAR_CHAIN, &gmp.message_id);
        let cmd_hex = hex_encode_prefixed(&cmd_id);
        let src = ItsSourceEvent {
            source_chain: AXELAR_STELLAR_CHAIN.to_owned(),
            destination_chain: AXELAR_SEPOLIA_CHAIN.to_owned(),
            message_id: gmp.message_id.clone(),
            command_id: gmp.command_id.clone().unwrap_or(cmd_hex),
            token_id,
            tx_hash: tx.tx_hash.clone(),
            height: tx.height.clone(),
            block_hash: tx.block_hash.clone(),
            payload_hash: gmp
                .payload_hash
                .clone()
                .unwrap_or_else(|| tx.block_hash.clone()),
            recipient,
            amount,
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
        let fee_raw = val
            .get("totalFee")
            .or_else(|| val.get("xlmStroops"))
            .or_else(|| val.get("result").and_then(|r| r.get("totalFee")))
            .ok_or_else(|| "missing totalFee in Axelar estimateITSFee response".to_owned())?;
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

fn parse_axelar_its_fields(body: &str) -> Result<(String, String, String), String> {
    let val: Value =
        serde_json::from_str(body).map_err(|e| format!("invalid Axelar GMP JSON: {e}"))?;
    let entry = val
        .get("data")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .unwrap_or(&val);
    let token_id = entry
        .get("tokenId")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing tokenId in Axelar GMP payload".to_owned())?;
    let parsed_tid = parse_hex32(token_id).map_err(|e| format!("invalid Axelar tokenId: {e}"))?;
    if parsed_tid == [0u8; 32] {
        return Err("Axelar tokenId must not be zero".to_owned());
    }
    let recipient = entry
        .get("recipient")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing recipient in Axelar GMP payload".to_owned())?;
    let _ = parse_evm_address(recipient).map_err(|e| format!("invalid recipient: {e:?}"))?;
    let amount_val = entry
        .get("amount")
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
    Ok((token_id.to_owned(), recipient.to_owned(), amount))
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
        let body = "{\"sourceChain\":\"stellar-2026-q1-2\",\"destinationChain\":\"ethereum-sepolia\",\"messageId\":\"msg-axl-1\",\"status\":\"source_gateway_called\",\"payloadHash\":\"0x2222222222222222222222222222222222222222222222222222222222222222\",\"tokenId\":\"0x7777777777777777777777777777777777777777777777777777777777777777\",\"recipient\":\"0xabcdefabcdefabcdefabcdefabcdefabcdefabcd\",\"amount\":\"250000\"}";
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
}
