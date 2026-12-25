//! Anonymous, read-only settlement receipt for a Stellar testnet burn, built only from public
//! chain reads. No database, no private associations, no caller-supplied endpoints.
//! Shape: `spec/fixtures/public-settlement/CONTRACT.md`.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::{Path, State};
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Json};
use orbitra_rail_cctp::message::{
    decode_stellar_strkey, hex_encode_prefixed as hex, stellar_to_message_units,
    stellar_usdc_sac_b32, validate_outbound_message, CctpError, CctpV2Message, Orb1Hook,
    OutboundMessageContext, StellarAddressKind, STELLAR_USDC_ASSET_ID,
};
use orbitra_rail_cctp::observe::{
    bind_attestation_to_message, parse_attestation_fixture_json, reconcile_fee_and_credit,
};
use orbitra_rail_common::RouteId;
use serde_json::{json, Value};
use sha3::{Digest, Keccak256};
use tokio::sync::Semaphore;

use crate::auth::{format_utc_rfc3339, ApiError};
use crate::ratelimit;
use crate::treasury::AppState;

const MANIFEST: &str = include_str!("../../../config/testnet.manifest.json");
/// Vaults of recorded testnet runs under `evidence/`, trusted besides the manifest's current one.
const HISTORICAL_VAULTS: [&str; 3] = [
    "0xf5d94c706482e18f17580542d98cd9714f6fe180", // 24 December recovery drill
    "0xf286092ebf32a2a49fd3fd17fd3a260cc5e9c451", // low-capacity web recovery run
    "0x9187d2cef1e74640b5dfdbec708239b60f9267b3", // CLI proofs
];
const USDC: &str = "0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";
const RECOVERY_DELAY_SECS: u64 = 86_400;
/// (page size, page limit) for `eth_getLogs` on the primary and on the archive host.
// shortcut: the free archive host allows 100 blocks, so only claims finished within ~20 hours of
// the mint are recoverable from it; configure a paid archive URL or index vault events.
const PRIMARY_PAGES: (u64, u64) = (10_000, 20);
const ARCHIVE_PAGES: (u64, u64) = (100, 60);
const LOG_PAGES_IN_FLIGHT: usize = 8;
const MAX_LOOKUPS_IN_FLIGHT: usize = 8;
const MAX_UPSTREAM_BODY: usize = 2 << 20;

/// Operator-configured upstream hosts.
#[derive(Clone)]
pub struct Sources {
    pub horizon: String,
    pub iris: String,
    pub rpc: String,
    /// Second Sepolia host for history the primary has pruned.
    pub archive: String,
    http: reqwest::Client,
    /// Lookups that may run at once, across all callers.
    slots: Arc<Semaphore>,
}

impl Sources {
    pub fn new(horizon: String, iris: String, rpc: String, archive: String) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("orbitra-public-settlement")
            .build()
            .expect("static reqwest client");
        Self {
            horizon,
            iris,
            rpc,
            archive,
            http,
            slots: Arc::new(Semaphore::new(MAX_LOOKUPS_IN_FLIGHT)),
        }
    }

    fn from_env() -> Self {
        let var = |name: &str, default: &str| {
            std::env::var(name)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| default.to_owned())
                .trim_end_matches('/')
                .to_owned()
        };
        Self::new(
            var("ORBITRA_HORIZON_URL", "https://horizon-testnet.stellar.org"),
            var("ORBITRA_IRIS_URL", "https://iris-api-sandbox.circle.com"),
            var(
                "ORBITRA_SEPOLIA_RPC_URL",
                "https://ethereum-sepolia-rpc.publicnode.com",
            ),
            var(
                "ORBITRA_SEPOLIA_ARCHIVE_RPC_URL",
                "https://sepolia.drpc.org",
            ),
        )
    }
}

pub fn routes() -> axum::Router<AppState> {
    routes_with(Sources::from_env())
}

fn routes_with(sources: Sources) -> axum::Router<AppState> {
    axum::Router::new()
        .route("/api/v1/public/settlements/{sourceHash}", get(handle))
        .layer(Extension(Arc::new(sources)))
}

async fn handle(
    State(state): State<AppState>,
    Extension(sources): Extension<Arc<Sources>>,
    Path(hash): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let trace = state.auth.next_trace_id();
    if hash.len() != 64 || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(ApiError::invalid_request(trace));
    }
    let window = Duration::from_secs(60);
    let client = ratelimit::extract_client_key(&headers);
    ratelimit::check_rate_limit("public-settlement", &client, 20, window, &trace)?;
    // Forwarded-for is spoofable; this one caps the load on the public providers.
    ratelimit::check_rate_limit("public-settlement-all", "all", 120, window, &trace)?;
    let _slot = sources
        .slots
        .try_acquire()
        .map_err(|_| ApiError::rate_limited(&trace, 2))?;
    let body = receipt(&sources, &hash).await;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response())
}

/// Why the trace ended early: the `evidence.completeness` value and a public sentence.
type Stop = (&'static str, &'static str);
const UNAVAILABLE: &str = "UNAVAILABLE";
const PENDING: &str = "PENDING";
const AMBIGUOUS: &str = "AMBIGUOUS";
const CONTRADICTORY: &str = "CONTRADICTORY";
const UNSUPPORTED: &str = "UNSUPPORTED";

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn blank(hash: &str) -> Value {
    json!({
        "version": 1,
        "route": { "protocol": "CCTP_V2", "sourceNetwork": "stellar-testnet", "destinationChainId": 11_155_111,
                   "sourceDomain": 27, "destinationDomain": 0, "action": "REFERENCE_DEPOSIT" },
        "evidence": { "mode": "LIVE", "completeness": "COMPLETE", "observedAt": format_utc_rfc3339(now()),
                      "finalizedBlock": null, "missing": [] },
        "source": { "txHash": hash, "status": "UNKNOWN", "ledger": null, "asset": "USDC", "decimals": 7, "amount": null },
        "delivery": { "state": "UNKNOWN", "nonce": null, "txHash": null },
        "application": { "result": "UNKNOWN", "attempts": [] },
        "disposition": { "holder": "UNKNOWN", "claimState": null, "chainId": 11_155_111, "address": null,
                         "amount": null, "txHash": null },
        "amounts": { "asset": "USDC", "decimals": 6, "gross": null, "fee": null, "net": null,
                     "deposited": null, "reclaimed": null },
        "binding": { "digest": null, "vault": null, "target": null, "token": null, "beneficiary": null,
                     "depositCap": null },
        "eligibility": { "reclaimAt": null },
        "nextAction": "REVIEW_EVIDENCE",
        "explanation": ""
    })
}

pub async fn receipt(sources: &Sources, hash: &str) -> Value {
    let mut r = blank(hash);
    let outcome = tokio::time::timeout(Duration::from_secs(25), trace(sources, hash, &mut r))
        .await
        .unwrap_or(Err((UNAVAILABLE, "The public providers took too long.")));
    let (next, explanation) = match outcome {
        Ok(()) => verdict(&r),
        Err((completeness, why)) => {
            r = stopped(hash, r, completeness);
            r["evidence"]["missing"] = json!([why]);
            match completeness {
                PENDING => ("WAIT", format!("{why} Wait and check again.")),
                UNSUPPORTED => (
                    "REVIEW_EVIDENCE",
                    format!("{why} Use the single-transaction lookup."),
                ),
                _ => (
                    "REVIEW_EVIDENCE",
                    format!("{why} This is not proof that the money did not move."),
                ),
            }
        }
    };
    r["nextAction"] = json!(next);
    r["explanation"] = json!(explanation);
    r
}

/// A receipt that stopped early says nothing about the destination: what was read on the way there
/// was not checked to the end. A pending one keeps how far delivery got.
fn stopped(hash: &str, mut seen: Value, completeness: &str) -> Value {
    let mut r = blank(hash);
    r["source"] = seen["source"].take();
    r["evidence"]["finalizedBlock"] = seen["evidence"]["finalizedBlock"].take();
    r["evidence"]["completeness"] = json!(completeness);
    if completeness == PENDING {
        r["delivery"]["state"] = seen["delivery"]["state"].take();
        r["delivery"]["nonce"] = seen["delivery"]["nonce"].take();
    }
    if completeness == UNSUPPORTED {
        r["route"] = Value::Null;
        r["disposition"]["chainId"] = Value::Null;
    }
    r
}

fn verdict(r: &Value) -> (&'static str, String) {
    let net = r["amounts"]["net"]
        .as_str()
        .and_then(|s| s.parse::<u128>().ok())
        .map(usdc)
        .unwrap_or_default();
    match r["disposition"]["claimState"].as_u64() {
        Some(1) => (
            "WAIT",
            format!("{net} USDC arrived and is held in the vault. No deposit has been credited yet."),
        ),
        Some(2) => (
            "BENEFICIARY_MAY_RETRY_OR_RECLAIM",
            format!("{net} USDC arrived and is held in the vault. Only the approved beneficiary can retry or reclaim it."),
        ),
        Some(3) => (
            "NONE",
            if r["disposition"]["holder"] == "BENEFICIARY" {
                format!("{net} USDC was deposited. The beneficiary later withdrew it.")
            } else {
                format!("{net} USDC arrived and was deposited. The application credits the beneficiary. Nothing to recover.")
            },
        ),
        Some(4) => (
            "DO_NOT_PAY_AGAIN_REVIEW",
            reclaimed(r, &net),
        ),
        _ => (
            "NONE",
            "The Stellar transaction failed. It burned nothing.".to_owned(),
        ),
    }
}

/// Names the cap only when every attempt was rejected for capacity and the net really exceeds it.
fn reclaimed(r: &Value, net: &str) -> String {
    let units = |v: &Value| v.as_str().and_then(|s| s.parse::<u128>().ok());
    let attempts = r["application"]["attempts"].as_array();
    let rejections = attempts
        .filter(|a| a.iter().all(|a| a["reasonCode"] == 15))
        .map_or(0, Vec::len);
    let cap = units(&r["binding"]["depositCap"])
        .filter(|&cap| units(&r["amounts"]["net"]).is_some_and(|n| n > cap));
    match (rejections, cap) {
        (1.., Some(cap)) => {
            let what = match rejections {
                1 => "The deposit was".to_owned(),
                2 => "Both deposits were".to_owned(),
                n => format!("All {n} deposits were"),
            };
            format!("{net} USDC arrived. {what} rejected by the {} cap. The beneficiary reclaimed {net} on Sepolia. A return to Stellar is a separate transfer.", usdc(cap))
        }
        _ => format!("{net} USDC arrived and was not deposited. The beneficiary reclaimed it on Sepolia. A return to Stellar is a separate transfer."),
    }
}

/// 6-decimal base units as a display amount with at least two decimals.
fn usdc(units: u128) -> String {
    let frac = format!("{:06}", units % 1_000_000);
    let keep = frac.trim_end_matches('0').len().max(2);
    format!("{}.{}", units / 1_000_000, &frac[..keep])
}

/// Horizon decimal amount to 7-decimal base units.
fn stellar_units(s: &str) -> Option<i128> {
    let (int, frac) = s.split_once('.')?;
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    (digits(int) && digits(frac) && frac.len() == 7).then(|| format!("{int}{frac}").parse().ok())?
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.strip_prefix("0x").unwrap_or(s);
    if !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

fn keccak(signature: &str) -> String {
    hex(&Keccak256::digest(signature.as_bytes()))
}

/// The 32-byte ABI words of a hex string.
fn words(v: &Value) -> Option<Vec<[u8; 32]>> {
    let raw = unhex(v.as_str()?)?;
    let (chunks, rest) = raw.as_chunks::<32>();
    rest.is_empty().then(|| chunks.to_vec())
}

fn word_u128(w: &[u8; 32]) -> Option<u128> {
    w[..16]
        .iter()
        .all(|b| *b == 0)
        .then(|| u128::from_be_bytes(w[16..].try_into().expect("16 bytes")))
}

fn word_address(w: &[u8; 32]) -> String {
    hex(&w[12..])
}

fn quantity(v: &Value) -> Option<u64> {
    u64::from_str_radix(v.as_str()?.strip_prefix("0x")?, 16).ok()
}

/// An indexed event topic naming `address`.
fn names(topic: &Value, address: &str) -> bool {
    same(topic, &format!("0x{:0>64}", &address[2..]))
}

fn same(v: &Value, want: &str) -> bool {
    v.as_str().is_some_and(|s| s.eq_ignore_ascii_case(want))
}

const RPC_DOWN: Stop = (UNAVAILABLE, "The Sepolia RPC could not be read.");
const BAD_VAULT_DATA: Stop = (UNAVAILABLE, "The vault returned unreadable data.");
const MISMATCH: Stop = (
    CONTRADICTORY,
    "The chain records do not agree with the Circle message.",
);

/// The body as JSON, or nothing when it is unreadable or larger than any real answer.
async fn bounded_json(mut res: reqwest::Response) -> Option<Value> {
    let mut body = Vec::new();
    while let Some(chunk) = res.chunk().await.ok()? {
        if body.len() + chunk.len() > MAX_UPSTREAM_BODY {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).ok()
}

impl Sources {
    async fn get(&self, url: String) -> Result<(u16, Value), ()> {
        let res = self.http.get(url).send().await.map_err(drop)?;
        let status = res.status().as_u16();
        let body = bounded_json(res).await;
        if status == 200 && body.is_none() {
            return Err(());
        }
        Ok((status, body.unwrap_or(Value::Null)))
    }

    /// A copy that reads only hosts which report Sepolia. A host on another network refuses the
    /// receipt; one that does not answer is replaced by the other.
    async fn on_sepolia(&self) -> Result<Sources, Stop> {
        let params = json!([]);
        let (primary, archive) = tokio::join!(
            self.rpc_at(&self.rpc, "eth_chainId", &params),
            self.rpc_at(&self.archive, "eth_chainId", &params),
        );
        if [&primary, &archive]
            .iter()
            .any(|id| matches!(id, Ok(v) if quantity(v) != Some(11_155_111)))
        {
            return Err((UNAVAILABLE, "The configured RPC is not Sepolia."));
        }
        let mut confirmed = self.clone();
        match (primary, archive) {
            (Err(stop), Err(_)) => return Err(stop),
            (Err(_), Ok(_)) => confirmed.rpc.clone_from(&self.archive),
            (Ok(_), Err(_)) => confirmed.archive.clone_from(&self.rpc),
            (Ok(_), Ok(_)) => {}
        }
        Ok(confirmed)
    }

    /// Primary first, then the archive host: a pruning node answers null or an error for old data.
    async fn rpc(&self, method: &str, params: Value) -> Result<Value, Stop> {
        let first = self.rpc_at(&self.rpc, method, &params).await;
        if matches!(&first, Ok(v) if !v.is_null()) {
            return first;
        }
        match self.rpc_at(&self.archive, method, &params).await {
            Ok(v) if !v.is_null() => Ok(v),
            _ => first,
        }
    }

    fn rpc_at(
        &self,
        host: &str,
        method: &str,
        params: &Value,
    ) -> impl std::future::Future<Output = Result<Value, Stop>> + Send + 'static {
        let call = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        let request = self.http.post(host).json(&call);
        async move {
            let res = request.send().await.map_err(|_| RPC_DOWN)?;
            if !res.status().is_success() {
                return Err(RPC_DOWN);
            }
            let mut body = bounded_json(res).await.ok_or(RPC_DOWN)?;
            if !body["error"].is_null() {
                return Err(RPC_DOWN);
            }
            body.get_mut("result").map(Value::take).ok_or(RPC_DOWN)
        }
    }

    async fn view(
        &self,
        to: &str,
        signature: &str,
        arg: &str,
        block: u64,
    ) -> Result<Vec<[u8; 32]>, Stop> {
        let data = format!("{}{arg}", &keccak(signature)[..10]);
        let out = self
            .rpc(
                "eth_call",
                json!([{"to": to, "data": data}, format!("0x{block:x}")]),
            )
            .await?;
        words(&out).filter(|w| !w.is_empty()).ok_or(BAD_VAULT_DATA)
    }

    /// A successful receipt in a canonical block at or below `finalized`.
    async fn final_receipt(&self, tx: &str, finalized: u64) -> Result<Value, Stop> {
        const NOT_FINAL: Stop = (PENDING, "The destination transaction is not final yet.");
        const UNREADABLE: Stop = (
            UNAVAILABLE,
            "The destination transaction could not be read.",
        );
        let rc = self.rpc("eth_getTransactionReceipt", json!([tx])).await?;
        // A null receipt means this node does not have it, not that it never happened.
        let block = quantity(&rc["blockNumber"]).ok_or(UNREADABLE)?;
        if block > finalized {
            return Err(NOT_FINAL);
        }
        let header = self
            .rpc(
                "eth_getBlockByNumber",
                json!([format!("0x{block:x}"), false]),
            )
            .await?;
        if header["hash"].as_str().ok_or(UNREADABLE)?
            != rc["blockHash"].as_str().unwrap_or_default()
        {
            return Err(NOT_FINAL);
        }
        if rc["status"] != "0x1" {
            return Err(MISMATCH);
        }
        Ok(rc)
    }
}

struct LogQuery<'a> {
    vault: &'a str,
    digest: &'a str,
    /// Funded, Rejected, Applied, Reclaimed.
    topics: &'a [String; 4],
    start: u64,
    finalized: u64,
}

impl Sources {
    /// This claim's events, ordered and de-duplicated by (block, log index).
    async fn vault_logs(
        &self,
        host: &str,
        (size, limit): (u64, u64),
        q: &LogQuery<'_>,
    ) -> Result<BTreeMap<(u64, u64), Value>, Stop> {
        const NO_HISTORY: Stop = (
            UNAVAILABLE,
            "Vault event history is not available from the configured RPC.",
        );
        let [_, _, applied, reclaimed] = q.topics;
        let mut events: BTreeMap<(u64, u64), Value> = BTreeMap::new();
        let mut from = q.start;
        let mut pages = 0;
        while from <= q.finalized {
            if pages == limit {
                return Err((UNAVAILABLE, "The vault history is too long to read here."));
            }
            let mut batch = tokio::task::JoinSet::new();
            while from <= q.finalized && pages < limit && batch.len() < LOG_PAGES_IN_FLIGHT {
                let to = q.finalized.min(from + size - 1);
                batch.spawn(self.rpc_at(
                    host,
                    "eth_getLogs",
                    &json!([{"address": q.vault, "fromBlock": format!("0x{from:x}"),
                        "toBlock": format!("0x{to:x}"), "topics": [q.topics, q.digest]}]),
                ));
                from = to + 1;
                pages += 1;
            }
            while let Some(page) = batch.join_next().await {
                let logs = page.map_err(|_| NO_HISTORY)?.map_err(|_| NO_HISTORY)?;
                for log in logs.as_array().ok_or(NO_HISTORY)? {
                    // The filter is only a request: check emitter, digest, finality and removal again.
                    let (Some(block), Some(index)) =
                        (quantity(&log["blockNumber"]), quantity(&log["logIndex"]))
                    else {
                        continue;
                    };
                    if log["removed"] == true
                        || block > q.finalized
                        || !same(&log["address"], q.vault)
                        || !same(&log["topics"][1], q.digest)
                    {
                        continue;
                    }
                    if events
                        .insert((block, index), log.clone())
                        .is_some_and(|old| {
                            ["topics", "data", "transactionHash"]
                                .iter()
                                .any(|field| old[field] != log[field])
                        })
                    {
                        return Err(MISMATCH);
                    }
                }
            }
            // Spent and reclaimed are final: nothing can follow them.
            if events
                .values()
                .any(|l| same(&l["topics"][0], applied) || same(&l["topics"][0], reclaimed))
            {
                break;
            }
        }
        Ok(events)
    }
}

/// The one attested Stellar-to-Sepolia message that matches the burn and targets a trusted vault.
/// Circle may list several messages for one hash, so position is never used.
fn select_message(
    body: &Value,
    treasury: &[u8; 32],
    gross: u64,
) -> Result<(CctpV2Message, Value), Stop> {
    let vaults: Vec<String> = serde_json::from_str::<Value>(MANIFEST)
        .ok()
        .and_then(|m| {
            m["contracts"]["sepolia"]["orbitraVault"]
                .as_str()
                .map(str::to_owned)
        })
        .into_iter()
        .chain(HISTORICAL_VAULTS.map(str::to_owned))
        .map(|v| v.to_ascii_lowercase())
        .collect();
    let burn_token = stellar_usdc_sac_b32().map_err(|_| MISMATCH)?;
    let (mut matching, mut trusted, mut pending, mut bad) = (0, Vec::new(), false, false);
    for item in body["messages"].as_array().into_iter().flatten() {
        if item["status"] != "complete" {
            pending = true;
            continue;
        }
        let minimal = json!({"status": "complete", "attestation": item["attestation"],
            "message": item["message"], "eventNonce": item["eventNonce"]});
        let bound = parse_attestation_fixture_json(&minimal.to_string())
            .ok()
            .zip(item["message"].as_str().and_then(unhex))
            .map(|(att, raw)| bind_attestation_to_message(&att, &raw));
        let msg = match bound {
            Some(Ok(msg)) => msg,
            // Another destination chain: not this route.
            Some(Err(CctpError::InvalidDomain { .. } | CctpError::DomainSwap { .. })) => continue,
            _ => {
                bad = true;
                continue;
            }
        };
        if (msg.source_domain, msg.destination_domain) != (27, 0) {
            continue;
        }
        if msg.body.burn_token != burn_token
            || msg.body.amount != gross
            || msg.body.message_sender != *treasury
        {
            bad = true;
            continue;
        }
        matching += 1;
        if vaults.contains(&hex(&msg.destination_caller[12..])) {
            trusted.push((msg, item.clone()));
        }
    }
    match trusted.len() {
        1 => Ok(trusted.remove(0)),
        0 if matching > 0 => Err((
            UNSUPPORTED,
            "The transfer targets a contract this receipt does not support.",
        )),
        0 if pending => Err((PENDING, "Circle has not attested this burn yet.")),
        0 if bad => Err((CONTRADICTORY, "No Circle message matches this burn.")),
        0 => Err((
            UNSUPPORTED,
            "Circle lists no Stellar to Sepolia message for this transaction.",
        )),
        _ => Err((
            AMBIGUOUS,
            "Several Circle messages match this burn equally well.",
        )),
    }
}

async fn trace(sources: &Sources, hash: &str, r: &mut Value) -> Result<(), Stop> {
    // Source burn.
    const HORIZON_DOWN: Stop = (UNAVAILABLE, "Stellar Horizon could not be read.");
    let url = format!("{}/transactions/{hash}", sources.horizon);
    let (status, tx) = sources.get(url.clone()).await.map_err(|()| HORIZON_DOWN)?;
    if status == 404 {
        return Err((
            UNAVAILABLE,
            "Stellar testnet has no record of this transaction.",
        ));
    }
    let successful = tx["successful"]
        .as_bool()
        .filter(|_| status == 200)
        .ok_or(HORIZON_DOWN)?;
    r["source"]["ledger"] = tx["ledger"].clone();
    if !successful {
        r["source"]["status"] = json!("FAILED");
        return Ok(());
    }
    let (ops, iris) = tokio::join!(
        sources.get(format!("{url}/operations?limit=20")),
        sources.get(format!(
            "{}/v2/messages/27?transactionHash={hash}",
            sources.iris
        )),
    );
    let (status, ops) = ops.map_err(|()| HORIZON_DOWN)?;
    let ops = ops["_embedded"]["records"]
        .as_array()
        .filter(|_| status == 200)
        .ok_or(HORIZON_DOWN)?;
    let issuer = STELLAR_USDC_ASSET_ID.rsplit(':').next().unwrap_or_default();
    let changes: Vec<&Value> = ops
        .iter()
        .flat_map(|o| o["asset_balance_changes"].as_array().into_iter().flatten())
        .filter(|c| c["asset_code"] == "USDC" && c["asset_issuer"] == issuer)
        .collect();
    let burns: Vec<&&Value> = changes.iter().filter(|c| c["type"] == "burn").collect();
    let burn = match burns[..] {
        [one] => *one,
        [] => return Err((UNSUPPORTED, "This transaction burned no testnet USDC.")),
        _ => return Err((AMBIGUOUS, "This transaction burned USDC more than once.")),
    };
    let amount = burn["amount"]
        .as_str()
        .and_then(stellar_units)
        .ok_or(HORIZON_DOWN)?;
    r["source"]["status"] = json!("BURNED");
    r["source"]["amount"] = json!(amount.to_string());
    // The treasury is whoever handed the burned USDC to the messenger.
    let treasury = changes
        .iter()
        .find(|c| c["type"] == "transfer" && c["to"] == burn["from"])
        .and_then(|c| c["from"].as_str())
        .and_then(|a| decode_stellar_strkey(a, Some(StellarAddressKind::Contract)).ok())
        .ok_or((
            UNSUPPORTED,
            "The burn did not come from a treasury contract.",
        ))?;
    let gross = stellar_to_message_units(amount).map_err(|_| {
        (
            UNSUPPORTED,
            "The burned amount cannot be represented on Sepolia.",
        )
    })?;

    // Circle message.
    const IRIS_DOWN: Stop = (
        UNAVAILABLE,
        "Circle's attestation service could not be read.",
    );
    let (status, iris) = iris.map_err(|()| IRIS_DOWN)?;
    if status == 404 || (status == 200 && iris["messages"].as_array().is_some_and(Vec::is_empty)) {
        r["delivery"]["state"] = json!("PENDING");
        return Err((PENDING, "Circle has not published this burn yet."));
    }
    if status != 200 || !iris["messages"].is_array() {
        return Err(IRIS_DOWN);
    }
    let (msg, item) = select_message(&iris, &treasury, gross)?;

    // Vault configuration and claim, all read at one finalized height.
    let sources = &sources.on_sepolia().await?;
    let head = sources
        .rpc("eth_getBlockByNumber", json!(["finalized", false]))
        .await?;
    let finalized = quantity(&head["number"]).ok_or(RPC_DOWN)?;
    r["evidence"]["finalizedBlock"] = json!(finalized);
    let vault = hex(&msg.destination_caller[12..]);
    let first = |w: Vec<[u8; 32]>| w[0];
    let digest = hex(&Orb1Hook::decode(&msg.body.hook_data)
        .map_err(|_| MISMATCH)?
        .digest);
    let (source_treasury, target, token, transmitter, claim) = tokio::try_join!(
        sources.view(&vault, "sourceTreasury()", "", finalized),
        sources.view(&vault, "referenceDeposit()", "", finalized),
        sources.view(&vault, "token()", "", finalized),
        sources.view(&vault, "transmitter()", "", finalized),
        sources.view(&vault, "claims(bytes32)", &digest[2..], finalized),
    )?;
    let source_treasury = first(source_treasury);
    let target = word_address(&first(target));
    let token = word_address(&first(token));
    let transmitter = word_address(&first(transmitter));
    if token != USDC {
        return Err(MISMATCH);
    }
    let mut vault_address = [0u8; 20];
    vault_address.copy_from_slice(&msg.destination_caller[12..]);
    let mut target_address = [0u8; 20];
    target_address.copy_from_slice(&unhex(&target).ok_or(BAD_VAULT_DATA)?);
    let hook = validate_outbound_message(
        &msg,
        &OutboundMessageContext {
            expected_treasury: source_treasury,
            expected_vault: vault_address,
            expected_reference_deposit: Some(target_address),
            require_attested: true,
        },
    )
    .map_err(|_| MISMATCH)?;
    let capacity = word_u128(&first(
        sources.view(&target, "capacity()", "", finalized).await?,
    ))
    .ok_or(BAD_VAULT_DATA)?;
    let beneficiary = hex(&hook.beneficiary);
    let (fee, net) = (
        msg.body.fee_executed,
        msg.body.amount - msg.body.fee_executed,
    );
    r["binding"] = json!({"digest": digest, "vault": vault, "target": target, "token": token,
        "beneficiary": beneficiary, "depositCap": capacity.to_string()});
    r["amounts"]["gross"] = json!(gross.to_string());
    r["amounts"]["fee"] = json!(fee.to_string());
    r["amounts"]["net"] = json!(net.to_string());
    r["delivery"]["state"] = json!("ATTESTED");
    r["delivery"]["nonce"] = json!(hex(&msg.nonce));

    let [claim_beneficiary, claim_token, claim_net, funded_at, last_attempt, state] = claim[..]
    else {
        return Err(BAD_VAULT_DATA);
    };
    let state = word_u128(&state).ok_or(BAD_VAULT_DATA)?;
    let mint_tx = item["destinationMintTxHash"].as_str();
    if state == 0 {
        r["disposition"]["holder"] = json!("IN_TRANSIT");
        r["disposition"]["amount"] = json!(net.to_string());
        r["application"]["result"] = json!("NOT_ATTEMPTED");
        if let Some(tx) = mint_tx {
            sources.final_receipt(tx, finalized).await?;
            return Err(MISMATCH);
        }
        return Err((PENDING, "The vault has not been funded yet."));
    }
    let claim_net = word_u128(&claim_net).ok_or(BAD_VAULT_DATA)?;
    reconcile_fee_and_credit(
        RouteId::CctpStellarSepoliaUsdcV1,
        &gross.to_string(),
        &claim_net.to_string(),
        &fee.to_string(),
        &msg.body.max_fee.to_string(),
    )
    .map_err(|_| MISMATCH)?;
    if state > 4
        || word_address(&claim_beneficiary) != beneficiary
        || word_address(&claim_token) != token
    {
        return Err(MISMATCH);
    }
    let last_attempt = word_u128(&last_attempt).ok_or(BAD_VAULT_DATA)?;
    r["delivery"]["state"] = json!("FUNDED");
    let (holder, address) = match state {
        1 | 2 => ("VAULT", &vault),
        3 => ("APPLICATION", &target),
        _ => ("BENEFICIARY", &beneficiary),
    };
    r["disposition"] = json!({"holder": holder, "claimState": state as u64, "chainId": 11_155_111,
        "address": address, "amount": net.to_string(), "txHash": null});
    if state == 3 {
        r["application"]["result"] = json!("DEPOSITED");
    }

    // Vault events for this digest, from the mint to the finalized height.
    let mint = match mint_tx {
        Some(tx) => Some(sources.final_receipt(tx, finalized).await?),
        None => None,
    };
    let start = match &mint {
        Some(rc) => quantity(&rc["blockNumber"]).ok_or(RPC_DOWN)?,
        None => finalized.saturating_sub(PRIMARY_PAGES.0 - 1),
    };
    let topics = [
        "Funded(bytes32,address,uint256)",
        "Rejected(bytes32,uint32,uint16)",
        "Applied(bytes32,uint32,uint256)",
        "Reclaimed(bytes32,address,uint256)",
    ]
    .map(keccak);
    let [funded_topic, rejected_topic, applied_topic, reclaimed_topic] = &topics;
    let query = LogQuery {
        vault: &vault,
        digest: &digest,
        topics: &topics,
        start,
        finalized,
    };
    let events = match sources
        .vault_logs(&sources.rpc, PRIMARY_PAGES, &query)
        .await
    {
        // Pruned history shows up as an error or as nothing at all.
        Ok(events) if !events.is_empty() => events,
        Err(stop) if stop.0 == CONTRADICTORY => return Err(stop),
        _ => {
            sources
                .vault_logs(&sources.archive, ARCHIVE_PAGES, &query)
                .await?
        }
    };

    const INCOMPLETE: Stop = (UNAVAILABLE, "The vault event history is incomplete.");
    let (mut funded, mut applied, mut reclaimed) = (Vec::new(), Vec::new(), Vec::new());
    let mut attempts = Vec::new();
    for ((block, index), log) in &events {
        let data = words(&log["data"]).ok_or(INCOMPLETE)?;
        let number = |i: usize| data.get(i).and_then(word_u128).ok_or(INCOMPLETE);
        let tx = log["transactionHash"].as_str().ok_or(INCOMPLETE)?;
        let topic = &log["topics"][0];
        if same(topic, funded_topic) || same(topic, reclaimed_topic) {
            if number(0)? != claim_net || !names(&log["topics"][2], &beneficiary) {
                return Err(MISMATCH);
            }
            if same(topic, funded_topic) {
                funded.push(tx);
            } else {
                reclaimed.push(tx);
            }
            continue;
        }
        let rejected = same(topic, rejected_topic);
        if !rejected {
            if !same(topic, applied_topic) || number(1)? != claim_net {
                return Err(MISMATCH);
            }
            applied.push(tx);
        }
        attempts.push(json!({"attempt": number(0)? as u64,
            "outcome": if rejected { "REJECTED" } else { "DEPOSITED" },
            "reasonCode": if rejected { Some(number(1)? as u64) } else { None },
            "txHash": tx, "block": block, "logIndex": index}));
    }
    let funded_tx = match funded[..] {
        [one] => one,
        [] => return Err(INCOMPLETE),
        _ => return Err(MISMATCH),
    };
    // The funding transaction must be the one that consumed this Circle nonce.
    let rc = match mint {
        Some(rc) if mint_tx == Some(funded_tx) => rc,
        _ => sources.final_receipt(funded_tx, finalized).await?,
    };
    let received = keccak("MessageReceived(address,uint32,bytes32,bytes32,uint32,bytes)");
    let nonce = hex(&msg.nonce);
    if !rc["logs"].as_array().into_iter().flatten().any(|l| {
        same(&l["address"], &transmitter)
            && same(&l["topics"][0], &received)
            && same(&l["topics"][2], &nonce)
    }) {
        return Err(MISMATCH);
    }
    r["delivery"]["txHash"] = json!(funded_tx);
    r["disposition"]["txHash"] = json!(funded_tx);
    r["application"]["attempts"] = json!(attempts);
    if (attempts.len() as u128) < last_attempt {
        return Err(INCOMPLETE);
    }
    if !attempts
        .iter()
        .map(|a| a["attempt"].as_u64().unwrap_or(0) as u128)
        .eq(1..=last_attempt)
    {
        return Err(MISMATCH);
    }
    let terminal = (applied.len(), reclaimed.len());
    match (state, terminal) {
        (3, (1, 0)) | (4, (0, 1)) | (1 | 2, (0, 0)) => {}
        (3 | 4, (0, 0)) => return Err(INCOMPLETE),
        _ => return Err(MISMATCH),
    }
    r["application"]["result"] =
        json!(attempts
            .last()
            .map_or("NOT_ATTEMPTED", |a| if a["outcome"] == "DEPOSITED" {
                "DEPOSITED"
            } else {
                "REJECTED"
            }));
    r["amounts"]["deposited"] = json!(if state == 3 { net } else { 0 }.to_string());
    r["amounts"]["reclaimed"] = json!(if state == 4 { net } else { 0 }.to_string());
    match state {
        1 => {
            let at = word_u128(&funded_at).ok_or(BAD_VAULT_DATA)? as u64;
            r["eligibility"]["reclaimAt"] =
                json!(format_utc_rfc3339(at.saturating_add(RECOVERY_DELAY_SECS)));
        }
        3 => {
            if r["application"]["result"] != "DEPOSITED" {
                return Err(MISMATCH);
            }
            r["disposition"]["txHash"] = json!(applied[0]);
            let credit = sources
                .view(&target, "credits(bytes32)", &digest[2..], finalized)
                .await?;
            let [who, amount, withdrawn] = credit[..] else {
                return Err(BAD_VAULT_DATA);
            };
            if word_address(&who) != beneficiary || word_u128(&amount) != Some(claim_net) {
                return Err(MISMATCH);
            }
            if word_u128(&withdrawn) != Some(0) {
                r["disposition"]["holder"] = json!("BENEFICIARY");
                r["disposition"]["address"] = json!(beneficiary);
            }
        }
        4 => {
            r["disposition"]["txHash"] = json!(reclaimed[0]);
            // The event alone is not the payout: the token must have moved in the same transaction.
            let rc = sources.final_receipt(reclaimed[0], finalized).await?;
            let transfer = keccak("Transfer(address,address,uint256)");
            if !rc["logs"].as_array().into_iter().flatten().any(|l| {
                same(&l["address"], &token)
                    && same(&l["topics"][0], &transfer)
                    && names(&l["topics"][1], &vault)
                    && names(&l["topics"][2], &beneficiary)
                    && words(&l["data"]).and_then(|w| w.first().and_then(word_u128))
                        == Some(claim_net)
            }) {
                return Err(MISMATCH);
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../tests/e06/public_settlement.rs"]
mod tests;
