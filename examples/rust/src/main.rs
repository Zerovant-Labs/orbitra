use std::cell::Cell;
use std::collections::BTreeMap;
use std::process::ExitCode;
use std::time::Duration;

use orbitra_sdk::poll::{poll_intent, PollOptions, PollRuntime, PollStopReason};
use orbitra_sdk::{
    Action, Client, CreateIntentRequest, Error, ErrorCode, HttpMethod, HttpRequest, HttpResponse,
    IntentPageRequest, IntentRequest, MutationHeaders, NewIntent, OrbitraError, PageQuery,
    PlanRequest, ProposeRequest, QuoteRequest, ReceiptOutcome, RequestQuote, RouteId, Status,
    Transport,
};

const UUID_ORG: &str = "00000000-0000-4000-8000-000000000001";
const UUID_TREASURY: &str = "00000000-0000-4000-8000-000000000001";
const UUID_ACCOUNT: &str = "00000000-0000-4000-8000-000000000001";
const UUID_POLICY: &str = "00000000-0000-4000-8000-000000000001";
const UUID_DELEGATION: &str = "00000000-0000-4000-8000-000000000001";
const UUID_AGENT: &str = "00000000-0000-4000-8000-000000000010";
const UUID_QUOTE: &str = "00000000-0000-4000-8000-000000000001";
const UUID_INTENT: &str = "00000000-0000-4000-8000-000000000777";
const HASH_SPEC: &str = "0x1111111111111111111111111111111111111111111111111111111111111111";
const HASH_DIGEST: &str = "0xabababababababababababababababababababababababababababababababab";
const HASH_NONCE: &str = "0xcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";
const CSRF_TOKEN: &str = "0xefefefefefefefefefefefefefefefefefefefefefefefefefefefefefefefef";

const STELLAR_USDC: &str =
    "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
const SEPOLIA_USDC: &str = "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";
const SEPOLIA_BEN: &str = "0x1212121212121212121212121212121212121212";

struct LocalQuickstartTransport {
    poll_step: Cell<u32>,
    target_intent_id: String,
}

impl Transport for LocalQuickstartTransport {
    fn send(&self, req: HttpRequest) -> Result<HttpResponse, OrbitraError> {
        let headers = BTreeMap::new();
        if req.method == HttpMethod::Get && req.url.ends_with("/readyz") {
            return Ok(HttpResponse {
                status: 200,
                headers,
                body: "{\"status\":\"OK\",\"checkedAt\":\"2026-12-18T12:00:00Z\"}".to_owned(),
            });
        }
        if req.method == HttpMethod::Get && req.url.ends_with("/api/v1/capabilities") {
            return Ok(HttpResponse {
                status: 200,
                headers,
                body: format!(
                    "{{\"mode\":\"LOCAL\",\"version\":\"1.0.0\",\"spec\":\"{HASH_SPEC}\",\"webhooks\":false}}"
                ),
            });
        }
        if req.method == HttpMethod::Get && req.url.contains("/api/v1/routes") {
            return Ok(HttpResponse {
                status: 200,
                headers,
                body: format!(
                    "{{\"items\":[{{\"route\":\"cctp-stellar-sepolia-usdc-v1\",\"source\":\"stellar:testnet\",\"destination\":\"eip155:11155111\",\"asset\":\"{STELLAR_USDC}\",\"destinationAsset\":\"{SEPOLIA_USDC}\",\"actions\":[\"REFERENCE_DEPOSIT\"],\"evidence\":\"DOC_VERIFIED\",\"available\":true,\"reason\":\"Fixture CCTP route enabled\",\"checkedAt\":\"2026-12-18T12:00:00Z\"}}],\"next\":\"END\"}}"
                ),
            });
        }
        if req.method == HttpMethod::Post && req.url.ends_with("/api/v1/quotes") {
            return Ok(HttpResponse {
                status: 201,
                headers,
                body: format!(
                    "{{\"id\":\"{UUID_QUOTE}\",\"orgId\":\"{UUID_ORG}\",\"treasuryId\":\"{UUID_TREASURY}\",\"accountId\":\"{UUID_ACCOUNT}\",\"route\":\"cctp-stellar-sepolia-usdc-v1\",\"asset\":\"{STELLAR_USDC}\",\"gross\":\"10000000\",\"beneficiary\":\"{SEPOLIA_BEN}\",\"action\":\"REFERENCE_DEPOSIT\",\"destinationAsset\":\"{SEPOLIA_USDC}\",\"fee\":\"5000\",\"feeCap\":\"10000\",\"nativeAsset\":\"stellar:testnet/native\",\"nativeCap\":\"100000\",\"minimum\":\"990000\",\"expiresAt\":\"2026-12-18T12:15:00Z\",\"snapshot\":\"fixture-snapshot-r21\"}}"
                ),
            });
        }
        if req.method == HttpMethod::Post
            && req.url.ends_with(&format!(
                "/api/v1/treasuries/{UUID_TREASURY}/agent-proposals"
            ))
        {
            return Ok(HttpResponse {
                status: 201,
                headers,
                body: format!(
                    "{{\"id\":\"{UUID_QUOTE}\",\"orgId\":\"{UUID_ORG}\",\"treasuryId\":\"{UUID_TREASURY}\",\"delegationId\":\"{UUID_DELEGATION}\",\"quoteId\":\"{UUID_QUOTE}\",\"reason\":\"Fixture deficit\",\"snapshot\":\"{HASH_SPEC}\",\"target\":\"10000000\",\"createdAt\":\"2026-12-18T12:00:00Z\"}}"
                ),
            });
        }
        if req.method == HttpMethod::Post
            && req
                .url
                .ends_with(&format!("/api/v1/treasuries/{UUID_TREASURY}/intents"))
        {
            return Ok(HttpResponse {
                status: 201,
                headers,
                body: format!(
                    "{{\"id\":\"{}\",\"orgId\":\"{UUID_ORG}\",\"treasuryId\":\"{UUID_TREASURY}\",\"quoteId\":\"{UUID_QUOTE}\",\"policyId\":\"{UUID_POLICY}\",\"proposerId\":\"{UUID_AGENT}\",\"nonce\":\"{HASH_NONCE}\",\"digest\":\"{HASH_DIGEST}\",\"deadline\":\"2026-12-18T12:15:00Z\",\"status\":\"DRAFT\",\"revision\":1}}",
                    self.target_intent_id
                ),
            });
        }
        if req.method == HttpMethod::Get
            && req.url.contains(&format!(
                "/api/v1/intents/{}/timeline",
                self.target_intent_id
            ))
        {
            return Ok(HttpResponse {
                status: 200,
                headers,
                body: format!(
                    "{{\"items\":[{{\"id\":\"{}\",\"orgId\":\"{UUID_ORG}\",\"subjectId\":\"{}\",\"machine\":\"action\",\"prior\":\"ACTION_PENDING\",\"next\":\"COMPLETED\",\"actor\":\"INDEXER\",\"type\":\"orbitra.action.completed.v1\",\"revision\":3,\"evidenceId\":\"{HASH_SPEC}\",\"attempt\":1,\"effectiveAt\":\"2026-12-18T12:00:40Z\",\"observedAt\":\"2026-12-18T12:00:40Z\"}}],\"next\":\"END\"}}",
                    self.target_intent_id, self.target_intent_id
                ),
            });
        }
        if req.method == HttpMethod::Get
            && req.url.ends_with(&format!(
                "/api/v1/intents/{}/receipt",
                self.target_intent_id
            ))
        {
            return Ok(HttpResponse {
                status: 200,
                headers,
                body: format!(
                    "{{\"id\":\"{}\",\"orgId\":\"{UUID_ORG}\",\"intentId\":\"{}\",\"messageId\":\"{HASH_DIGEST}\",\"txId\":\"{HASH_SPEC}\",\"asset\":\"{SEPOLIA_USDC}\",\"actual\":\"995000\",\"fee\":\"5000\",\"beneficiary\":\"{SEPOLIA_BEN}\",\"observedAt\":\"2026-12-18T12:00:40Z\"}}",
                    self.target_intent_id, self.target_intent_id
                ),
            });
        }
        if req.method == HttpMethod::Get
            && req.url.ends_with(&format!(
                "/api/v1/intents/{}/recovery",
                self.target_intent_id
            ))
        {
            return Ok(HttpResponse {
                status: 200,
                headers,
                body: "{\"claims\":[],\"mayRetry\":false,\"mayReclaim\":false,\"reason\":\"Terminal action completed on Sepolia receiver\"}".to_owned(),
            });
        }
        if req.method == HttpMethod::Get
            && req
                .url
                .ends_with(&format!("/api/v1/intents/{}", self.target_intent_id))
        {
            let next_step = self.poll_step.get() + 1;
            self.poll_step.set(next_step);
            let (status, revision) = if next_step == 1 {
                ("ACTION_PENDING", 2)
            } else {
                ("COMPLETED", 3)
            };
            return Ok(HttpResponse {
                status: 200,
                headers,
                body: format!(
                    "{{\"id\":\"{}\",\"orgId\":\"{UUID_ORG}\",\"treasuryId\":\"{UUID_TREASURY}\",\"quoteId\":\"{UUID_QUOTE}\",\"policyId\":\"{UUID_POLICY}\",\"proposerId\":\"{UUID_AGENT}\",\"nonce\":\"{HASH_NONCE}\",\"digest\":\"{HASH_DIGEST}\",\"deadline\":\"2026-12-18T12:15:00Z\",\"status\":\"{status}\",\"revision\":{revision}}}",
                    self.target_intent_id
                ),
            });
        }

        Err(OrbitraError::invalid_request(format!(
            "Unhandled quickstart request: {}",
            req.url
        )))
    }
}

struct FakeClock {
    now_ms: Cell<u64>,
}

impl PollRuntime for FakeClock {
    fn now_ms(&self) -> u64 {
        self.now_ms.get()
    }

    fn sleep(&self, duration: Duration) {
        let delta = u64::try_from(duration.as_millis()).unwrap_or(0);
        self.now_ms.set(self.now_ms.get().saturating_add(delta));
    }
}

struct LiveHttpTransport {
    runtime: tokio::runtime::Runtime,
    client: reqwest::Client,
    session_cookie: Option<String>,
}

impl LiveHttpTransport {
    fn from_env() -> Result<Self, OrbitraError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|err| OrbitraError::unavailable(format!("tokio init failed: {err}")))?;
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|err| OrbitraError::unavailable(format!("reqwest init failed: {err}")))?;
        let session_cookie = std::env::var("ORBITRA_SESSION_COOKIE")
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());
        Ok(Self {
            runtime,
            client,
            session_cookie,
        })
    }
}

impl Transport for LiveHttpTransport {
    fn send(&self, req: HttpRequest) -> Result<HttpResponse, OrbitraError> {
        self.runtime.block_on(async {
            let method = match req.method {
                HttpMethod::Get => reqwest::Method::GET,
                HttpMethod::Post => reqwest::Method::POST,
                HttpMethod::Put => reqwest::Method::PUT,
                HttpMethod::Delete => reqwest::Method::DELETE,
            };
            let mut builder = self.client.request(method, &req.url);
            for (k, v) in req.headers {
                builder = builder.header(&k, &v);
            }
            if let Some(cookie) = &self.session_cookie {
                builder = builder.header("cookie", cookie);
            }
            if let Some(body) = req.body {
                builder = builder
                    .header("content-type", "application/json")
                    .body(body);
            }
            let res = builder
                .send()
                .await
                .map_err(|err| OrbitraError::unavailable(format!("HTTP request failed: {err}")))?;
            let status = res.status().as_u16();
            let mut headers = BTreeMap::new();
            for (k, v) in res.headers() {
                if let Ok(val) = v.to_str() {
                    headers.insert(k.as_str().to_ascii_lowercase(), val.to_owned());
                }
            }
            let body = res.text().await.map_err(|err| {
                OrbitraError::unavailable(format!("HTTP body read failed: {err}"))
            })?;
            Ok(HttpResponse {
                status,
                headers,
                body,
            })
        })
    }
}

enum ExampleTransport {
    Local(LocalQuickstartTransport),
    Live(LiveHttpTransport),
}

impl Transport for ExampleTransport {
    fn send(&self, req: HttpRequest) -> Result<HttpResponse, OrbitraError> {
        match self {
            Self::Local(inner) => inner.send(req),
            Self::Live(inner) => inner.send(req),
        }
    }
}

fn env_opt(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn build_transport_and_base_url(
    poll_step: u32,
    target_intent_id: &str,
) -> Result<(String, ExampleTransport, bool), OrbitraError> {
    if let Some(api_url) = env_opt("ORBITRA_API_URL") {
        let transport = LiveHttpTransport::from_env()?;
        return Ok((api_url, ExampleTransport::Live(transport), true));
    }
    let transport = LocalQuickstartTransport {
        poll_step: Cell::new(poll_step),
        target_intent_id: target_intent_id.to_owned(),
    };
    Ok((
        "http://127.0.0.1:8080".to_owned(),
        ExampleTransport::Local(transport),
        false,
    ))
}

fn run_health() -> Result<(), OrbitraError> {
    let (base_url, transport, is_live) = build_transport_and_base_url(0, UUID_INTENT)?;
    let client = Client::new(base_url.clone(), &transport)?;
    let ready = client.ready()?;
    let caps = client.capabilities()?;
    println!(
        "{{\"command\":\"health\",\"live\":{},\"baseUrl\":\"{}\",\"readyStatus\":{},\"mode\":\"{:?}\",\"version\":\"{}\",\"spec\":\"{}\"}}",
        is_live,
        base_url,
        ready.status(),
        caps.mode,
        caps.version,
        caps.spec
    );
    Ok(())
}

fn run_routes() -> Result<(), OrbitraError> {
    let (base_url, transport, is_live) = build_transport_and_base_url(0, UUID_INTENT)?;
    let client = Client::new(base_url.clone(), &transport)?;
    let page = client.routes(PageQuery {
        cursor: None,
        limit: Some(20),
    })?;
    let ids = page
        .body
        .items
        .iter()
        .map(|item| {
            format!(
                "{{\"route\":\"{}\",\"available\":{},\"evidence\":\"{:?}\"}}",
                serde_route_str(&item.route),
                item.available,
                item.evidence
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    println!(
        "{{\"command\":\"routes\",\"live\":{},\"baseUrl\":\"{}\",\"count\":{},\"routes\":[{}]}}",
        is_live,
        base_url,
        page.body.items.len(),
        ids
    );
    Ok(())
}

fn serde_route_str(route: &RouteId) -> &'static str {
    match route {
        RouteId::CctpStellarSepoliaUsdcV1 => "cctp-stellar-sepolia-usdc-v1",
        RouteId::CctpSepoliaStellarUsdcV1 => "cctp-sepolia-stellar-usdc-v1",
        RouteId::OftStellarSepoliaOrblzV1 => "oft-stellar-sepolia-orblz-v1",
        RouteId::ItsStellarSepoliaOrbaxV1 => "its-stellar-sepolia-orbax-v1",
    }
}

// A live reference deposit pays only a Sepolia wallet your organization linked by signing in with it.
fn can_submit_live(get: impl Fn(&str) -> Option<String>) -> bool {
    [
        "ORBITRA_TREASURY_ID",
        "ORBITRA_ACCOUNT_ID",
        "ORBITRA_POLICY_ID",
        "ORBITRA_SESSION_COOKIE",
        "ORBITRA_BENEFICIARY",
    ]
    .iter()
    .all(|name| get(name).is_some())
}

fn run_quickstart(proposed: bool) -> Result<(), OrbitraError> {
    let (base_url, transport, is_live) = build_transport_and_base_url(0, UUID_INTENT)?;
    let csrf = env_opt("ORBITRA_CSRF_TOKEN").unwrap_or_else(|| CSRF_TOKEN.to_owned());
    let client = Client::new(base_url.clone(), &transport)?.with_csrf(csrf);

    let ready = client.ready()?;
    let caps = client.capabilities()?;

    if is_live && !can_submit_live(env_opt) {
        let page = client.routes(PageQuery {
            cursor: None,
            limit: Some(20),
        })?;
        println!(
            "{{\"command\":\"quickstart\",\"live\":true,\"readOnly\":true,\"baseUrl\":\"{}\",\"mode\":\"{:?}\",\"readyStatus\":{},\"routesCount\":{},\"note\":\"Set ORBITRA_TREASURY_ID, ORBITRA_ACCOUNT_ID, ORBITRA_POLICY_ID, ORBITRA_SESSION_COOKIE, and ORBITRA_BENEFICIARY (a linked Sepolia wallet) to submit live intents\"}}",
            base_url,
            caps.mode,
            ready.status(),
            page.body.items.len()
        );
        return Ok(());
    }

    let treasury_id = env_opt("ORBITRA_TREASURY_ID").unwrap_or_else(|| UUID_TREASURY.to_owned());
    let account_id = env_opt("ORBITRA_ACCOUNT_ID").unwrap_or_else(|| UUID_ACCOUNT.to_owned());
    let policy_id = env_opt("ORBITRA_POLICY_ID").unwrap_or_else(|| UUID_POLICY.to_owned());
    let beneficiary = env_opt("ORBITRA_BENEFICIARY").unwrap_or_else(|| SEPOLIA_BEN.to_owned());

    let (quote_idem, intent_idem, intent_nonce) = if is_live {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let pid = u128::from(std::process::id());
        let q_bytes = (nanos ^ (pid << 64)).to_be_bytes();
        let i_bytes = (nanos.wrapping_add(0x9e37_79b9) ^ (pid.rotate_left(17))).to_be_bytes();
        let mut q = q_bytes;
        q[6] = (q[6] & 0x0f) | 0x40;
        q[8] = (q[8] & 0x3f) | 0x80;
        let mut i = i_bytes;
        i[6] = (i[6] & 0x0f) | 0x40;
        i[8] = (i[8] & 0x3f) | 0x80;
        let fmt_uuid = |b: &[u8; 16]| {
            format!(
                "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
                b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
                b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
            )
        };
        let mut nonce = String::from("0x");
        for b in q_bytes.iter().chain(i_bytes.iter()) {
            nonce.push_str(&format!("{b:02x}"));
        }
        (fmt_uuid(&q), fmt_uuid(&i), nonce)
    } else {
        (
            "11111111-1111-4111-8111-111111111111".to_owned(),
            "22222222-2222-4222-8222-222222222222".to_owned(),
            HASH_NONCE.to_owned(),
        )
    };

    // `proposal`: an agent delegation asks the service for the amount; its quote feeds the intent.
    let (quote_id, gross, limits) = if proposed {
        let delegation_id = match env_opt("ORBITRA_DELEGATION_ID") {
            Some(id) => id,
            None if !is_live => UUID_DELEGATION.to_owned(),
            None => {
                return Err(OrbitraError::invalid_request(
                    "Set ORBITRA_DELEGATION_ID to run a live proposal",
                ))
            }
        };
        let proposal = client.propose(ProposeRequest {
            treasury_id: treasury_id.clone(),
            headers: MutationHeaders {
                idempotency_key: Some(quote_idem),
                csrf: None,
            },
            body: PlanRequest {
                delegation_id,
                account_id,
                beneficiary: beneficiary.clone(),
                target: "10000000".to_owned(),
            },
        })?;
        (
            proposal.body.quote_id.clone(),
            proposal.body.target.clone(),
            None,
        )
    } else {
        let quote = client.quote(RequestQuote {
            headers: MutationHeaders {
                idempotency_key: Some(quote_idem),
                csrf: None,
            },
            body: QuoteRequest {
                treasury_id: treasury_id.clone(),
                account_id,
                route: RouteId::CctpStellarSepoliaUsdcV1,
                asset: STELLAR_USDC.to_owned(),
                gross: "10000000".to_owned(),
                beneficiary: beneficiary.clone(),
                action: Action::ReferenceDeposit,
            },
        })?;
        (
            quote.id.clone(),
            quote.gross.clone(),
            Some((quote.minimum.clone(), quote.fee_cap.clone())),
        )
    };

    let intent = client.create_intent(CreateIntentRequest {
        treasury_id,
        headers: MutationHeaders {
            idempotency_key: Some(intent_idem),
            csrf: None,
        },
        body: NewIntent {
            quote_id,
            policy_id,
            nonce: intent_nonce,
        },
    })?;

    if is_live && format!("{:?}", intent.status) == "AwaitingApproval" {
        println!(
            "{{\"mode\":\"{:?}\",\"readyStatus\":{},\"intentId\":\"{}\",\"status\":\"AWAITING_APPROVAL\",\"nextStep\":\"Approve intent and run inspect with ORBITRA_INTENT_ID\"}}",
            caps.mode,
            ready.status(),
            intent.id
        );
        return Ok(());
    }

    let clock = FakeClock {
        now_ms: Cell::new(1_797_595_200_000),
    };
    let snapshot = if is_live {
        poll_intent(
            &client,
            PollOptions::new(intent.id.clone()),
            orbitra_sdk::poll::SystemPollRuntime,
        )?
    } else {
        poll_intent(&client, PollOptions::new(intent.id.clone()), clock)?
    };
    if snapshot.stop_reason != PollStopReason::Terminal {
        return Err(OrbitraError::invalid_request(
            "Quickstart poll did not reach Terminal",
        ));
    }

    let final_intent = snapshot
        .intent
        .as_ref()
        .ok_or_else(|| OrbitraError::invalid_request("Missing final intent"))?;
    let receipt = match snapshot.receipt {
        Some(ReceiptOutcome::Finalized(r)) => r,
        _ => return Err(OrbitraError::invalid_request("Missing finalized receipt")),
    };

    // A receipt counts only if it matches what this caller asked for. A proposal returns no quote,
    // so the fee cap and minimum are checked on the quoted path only.
    let atoms = |v: &str| v.parse::<u128>().ok();
    let within_limits = limits.is_none_or(|(minimum, fee_cap)| {
        matches!(
            (atoms(&receipt.actual), atoms(&minimum), atoms(&receipt.fee), atoms(&fee_cap)),
            (Some(actual), Some(min), Some(fee), Some(cap)) if actual >= min && fee <= cap
        )
    });
    let verified = final_intent.status == Status::Completed
        && receipt.intent_id == final_intent.id
        && receipt.asset == SEPOLIA_USDC
        && receipt.beneficiary.eq_ignore_ascii_case(&beneficiary)
        && within_limits;
    if !verified {
        return Err(OrbitraError {
            status: 409,
            error: Error {
                code: ErrorCode::StateConflict,
                message: format!(
                    "Receipt does not verify; intent is {}.",
                    status_label(final_intent.status.clone())
                ),
                next_step: format!("Run inspect {} before retrying.", final_intent.id),
                retryable: false,
                trace_id: UUID_ORG.to_owned(),
            },
            retry_after_secs: None,
        });
    }

    println!(
        "{{\"verified\":true,\"mode\":\"{:?}\",\"readyStatus\":{},\"intentId\":\"{}\",\"status\":\"{}\",\"asset\":\"{}\",\"gross\":\"{}\",\"actual\":\"{}\",\"fee\":\"{}\",\"beneficiary\":\"{}\"}}",
        caps.mode,
        ready.status(),
        final_intent.id,
        status_label(final_intent.status.clone()),
        receipt.asset,
        gross,
        receipt.actual,
        receipt.fee,
        receipt.beneficiary
    );
    Ok(())
}

fn status_label(status: orbitra_sdk::Status) -> &'static str {
    match status {
        orbitra_sdk::Status::Completed => "COMPLETED",
        orbitra_sdk::Status::Reclaimed => "RECLAIMED",
        orbitra_sdk::Status::ActionFailed => "ACTION_FAILED",
        _ => "OTHER",
    }
}

fn run_inspect(intent_id: &str) -> Result<(), OrbitraError> {
    let (base_url, transport, _) = build_transport_and_base_url(2, intent_id)?;
    let csrf = env_opt("ORBITRA_CSRF_TOKEN").unwrap_or_else(|| CSRF_TOKEN.to_owned());
    let client = Client::new(base_url, &transport)?.with_csrf(csrf);

    let intent_res = client.intent(IntentRequest {
        intent_id: intent_id.to_owned(),
    })?;
    let timeline_res = client.timeline(IntentPageRequest {
        intent_id: intent_id.to_owned(),
        query: PageQuery::default(),
    })?;
    let receipt_res = client.receipt(IntentRequest {
        intent_id: intent_id.to_owned(),
    })?;
    let recovery_res = client.recovery(IntentRequest {
        intent_id: intent_id.to_owned(),
    })?;

    let (actual, fee) = match &receipt_res.body {
        ReceiptOutcome::Finalized(r) => (r.actual.as_str(), r.fee.as_str()),
        ReceiptOutcome::Pending(_) => ("pending", "0"),
    };

    println!(
        "{{\"command\":\"inspect\",\"intentId\":\"{}\",\"status\":\"{}\",\"revision\":{},\"timelineCount\":{},\"actual\":\"{}\",\"fee\":\"{}\",\"mayRetry\":{},\"mayReclaim\":{},\"reason\":\"{}\"}}",
        intent_res.body.id,
        status_label(intent_res.body.status),
        intent_res.body.revision,
        timeline_res.body.items.len(),
        actual,
        fee,
        recovery_res.body.may_retry,
        recovery_res.body.may_reclaim,
        recovery_res.body.reason
    );
    Ok(())
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let outcome = match args.next().as_deref() {
        None | Some("quickstart") => run_quickstart(false),
        Some("proposal") => run_quickstart(true),
        Some("health") | Some("--health") => run_health(),
        Some("routes") | Some("--routes") => run_routes(),
        Some("inspect") | Some("--inspect") => {
            let target = args.next().unwrap_or_else(|| UUID_INTENT.to_owned());
            run_inspect(&target)
        }
        Some(other) => Err(OrbitraError::invalid_request(format!(
            "Unsupported example subcommand: {other}"
        ))),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            // Typed failure: branch on `code` and `retryable`, never on the message text.
            eprintln!(
                "{:?}: {} (retryable={}, next: {})",
                err.error.code, err.error.message, err.error.retryable, err.error.next_step
            );
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    // The API refuses the sample address, so a live run without a linked wallet stays read-only.
    #[test]
    fn live_submit_needs_every_identifier_and_a_beneficiary() {
        let all = [
            "ORBITRA_TREASURY_ID",
            "ORBITRA_ACCOUNT_ID",
            "ORBITRA_POLICY_ID",
            "ORBITRA_SESSION_COOKIE",
            "ORBITRA_BENEFICIARY",
        ];
        let without = |missing: &str| can_submit_live(|n| (n != missing).then(|| "set".to_owned()));
        assert!(without(""));
        for name in all {
            assert!(!without(name), "{name}");
        }
    }

    #[test]
    fn quickstart_health_routes_and_inspect_run_cleanly_on_local_transport() {
        run_health().expect("health example flow must succeed on local transport");
        run_routes().expect("routes example flow must succeed on local transport");
        run_quickstart(false).expect("quickstart example flow must succeed on local transport");
        run_quickstart(true).expect("proposal example flow must succeed on local transport");
        std::env::set_var("ORBITRA_BENEFICIARY", format!("0x{}", "34".repeat(20)));
        let err = run_quickstart(false).expect_err("receipt paid to someone else must fail");
        std::env::remove_var("ORBITRA_BENEFICIARY");
        assert_eq!(err.error.code, ErrorCode::StateConflict);
        run_inspect(UUID_INTENT).expect("inspect example flow must succeed on local transport");
    }

    #[test]
    fn live_http_transport_talks_to_loopback_http_server() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let srv = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().expect("accept");
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).expect("read");
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = if req.contains("GET /readyz ") {
                    "{\"status\":\"OK\",\"checkedAt\":\"2026-12-18T12:00:00Z\"}".to_owned()
                } else {
                    format!(
                        "{{\"mode\":\"TESTNET\",\"version\":\"1.0.0\",\"spec\":\"{HASH_SPEC}\",\"webhooks\":false}}"
                    )
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(resp.as_bytes()).expect("write");
            }
        });
        let transport = LiveHttpTransport::from_env().expect("live transport");
        let client = Client::new(format!("http://{addr}"), &transport).expect("live client");
        assert_eq!(client.ready().expect("ready").status(), 200);
        assert_eq!(
            client.capabilities().expect("caps").mode,
            orbitra_sdk::Mode::Testnet
        );
        srv.join().expect("server thread");
    }
}
