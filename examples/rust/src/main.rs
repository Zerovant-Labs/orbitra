use std::cell::Cell;
use std::collections::BTreeMap;
use std::process::ExitCode;
use std::time::Duration;

use orbitra_sdk::poll::{poll_intent, PollOptions, PollRuntime, PollStopReason};
use orbitra_sdk::{
    Action, Client, CreateIntentRequest, HttpMethod, HttpRequest, HttpResponse, IntentPageRequest,
    IntentRequest, MutationHeaders, NewIntent, OrbitraError, PageQuery, QuoteRequest,
    ReceiptOutcome, RequestQuote, RouteId, Transport,
};

const UUID_ORG: &str = "00000000-0000-4000-8000-000000000001";
const UUID_TREASURY: &str = "00000000-0000-4000-8000-000000000001";
const UUID_ACCOUNT: &str = "00000000-0000-4000-8000-000000000001";
const UUID_POLICY: &str = "00000000-0000-4000-8000-000000000001";
const UUID_AGENT: &str = "00000000-0000-4000-8000-000000000010";
const UUID_QUOTE: &str = "00000000-0000-4000-8000-000000000001";
const UUID_INTENT: &str = "00000000-0000-4000-8000-000000000777";
const HASH_SPEC: &str = "0x1111111111111111111111111111111111111111111111111111111111111111";
const HASH_DIGEST: &str = "0xabababababababababababababababababababababababababababababababab";
const HASH_NONCE: &str = "0xcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";
const CSRF_TOKEN: &str = "0xefefefefefefefefefefefefefefefefefefefefefefefefefefefefefefefef";

const STELLAR_USDC: &str = "stellar:testnet/credit_alphanum4/USDC:GA111111111111111111111111111111111111111111111111111111";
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

fn run_quickstart() -> Result<(), OrbitraError> {
    let transport = LocalQuickstartTransport {
        poll_step: Cell::new(0),
        target_intent_id: UUID_INTENT.to_owned(),
    };
    let client = Client::new("http://127.0.0.1:8080", &transport)?.with_csrf(CSRF_TOKEN);

    let ready = client.ready()?;
    let caps = client.capabilities()?;
    let quote = client.quote(RequestQuote {
        headers: MutationHeaders {
            idempotency_key: Some("11111111-1111-4111-8111-111111111111".to_owned()),
            csrf: None,
        },
        body: QuoteRequest {
            treasury_id: UUID_TREASURY.to_owned(),
            account_id: UUID_ACCOUNT.to_owned(),
            route: RouteId::CctpStellarSepoliaUsdcV1,
            asset: STELLAR_USDC.to_owned(),
            gross: "10000000".to_owned(),
            beneficiary: SEPOLIA_BEN.to_owned(),
            action: Action::ReferenceDeposit,
        },
    })?;

    let intent = client.create_intent(CreateIntentRequest {
        treasury_id: UUID_TREASURY.to_owned(),
        headers: MutationHeaders {
            idempotency_key: Some("22222222-2222-4222-8222-222222222222".to_owned()),
            csrf: None,
        },
        body: NewIntent {
            quote_id: quote.id.clone(),
            policy_id: UUID_POLICY.to_owned(),
            nonce: HASH_NONCE.to_owned(),
        },
    })?;

    let clock = FakeClock {
        now_ms: Cell::new(1_797_595_200_000),
    };
    let snapshot = poll_intent(&client, PollOptions::new(intent.id.clone()), clock)?;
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

    println!(
        "{{\"mode\":\"{:?}\",\"readyStatus\":{},\"intentId\":\"{}\",\"status\":\"{}\",\"asset\":\"{}\",\"gross\":\"{}\",\"actual\":\"{}\",\"fee\":\"{}\",\"beneficiary\":\"{}\"}}",
        caps.mode,
        ready.status(),
        final_intent.id,
        match final_intent.status {
            orbitra_sdk::Status::Completed => "COMPLETED",
            _ => "OTHER",
        },
        receipt.asset,
        quote.gross,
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
    let transport = LocalQuickstartTransport {
        poll_step: Cell::new(2),
        target_intent_id: intent_id.to_owned(),
    };
    let client = Client::new("http://127.0.0.1:8080", &transport)?.with_csrf(CSRF_TOKEN);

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
        None | Some("quickstart") => run_quickstart(),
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
            eprintln!("{:?}: {}", err.error.code, err.error.message);
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quickstart_and_inspect_run_cleanly_on_local_transport() {
        run_quickstart().expect("quickstart example flow must succeed on local transport");
        run_inspect(UUID_INTENT).expect("inspect example flow must succeed on local transport");
    }
}
