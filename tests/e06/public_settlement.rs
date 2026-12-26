//! T02, T05, T06 for the public settlement receipt. A local mock serves reads captured from the
//! testnet runs (`spec/fixtures/public-settlement/raw/`); each case tampers with one of them.

use super::*;
use axum::http::{StatusCode, Uri};

const HASH: &str = "4b79d7f91dd1eb18b3b10a351fb918367eed4052d22665c457f3984704920981";

const APPLIED: &str = "d468fe5fa5da2a665350b41d75d605b0fa50fa6f6c743e426c5d81300b17e4a9";

/// The mock's state, assembled from one directory of raw captures.
fn captured(case: &str) -> Value {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../spec/fixtures/public-settlement");
    let load = |path: String| -> Value {
        serde_json::from_slice(&std::fs::read(dir.join(path)).unwrap()).unwrap()
    };
    let raw = |file: &str| load(format!("raw/{case}/{file}"));
    let want = load(format!("{case}.json"));
    let state = raw("state.json");
    let iris = raw("iris-messages.json")["response"]["messages"][0].clone();
    let vault = want["binding"]["vault"].as_str().unwrap();
    let pad = |address: &str| format!("0x{:0>64}", &address[2..]);
    let (mut receipts, mut blocks, mut logs) = (json!({}), json!({}), Vec::new());
    let mut transmitter = String::new();
    let mut files: Vec<_> = std::fs::read_dir(dir.join(format!("raw/{case}")))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|f| f.starts_with("receipt-"))
        .collect();
    files.sort();
    for file in files {
        let rc = raw(&file)["response"].clone();
        for log in rc["logs"].as_array().unwrap() {
            if same(&log["address"], vault) {
                logs.push(log.clone());
            }
            if log["topics"][0]
                == keccak("MessageReceived(address,uint32,bytes32,bytes32,uint32,bytes)")
            {
                transmitter = log["address"].as_str().unwrap().to_owned();
            }
        }
        blocks[rc["blockNumber"].as_str().unwrap()] = rc["blockHash"].clone();
        receipts[rc["transactionHash"].as_str().unwrap()] = rc.clone();
    }
    logs.sort_by_key(|l| quantity(&l["blockNumber"]));
    let message = iris["message"].as_str().unwrap();
    json!({
        "transaction": raw("horizon-transaction.json")["response"],
        "operations": raw("horizon-operations.json")["response"]["_embedded"]["records"],
        "iris": iris,
        "finalized": state["block"],
        "blocks": blocks,
        "receipts": receipts,
        "logs": logs,
        "views": {
            "claims": state["response"]["claims"]["result"],
            "credits": state["response"]["credits"]["result"],
            "capacity": state["response"]["capacity"]["result"],
            // Immutables of the vault; byte 248 of the attested message is its source treasury.
            "sourceTreasury": format!("0x{}", &message[2 + 248 * 2..2 + 280 * 2]),
            "referenceDeposit": pad(want["binding"]["target"].as_str().unwrap()),
            "token": pad(USDC),
            "transmitter": pad(&transmitter),
        }
    })
}

fn drill() -> Value {
    captured("recovered-rejection")
}

fn reply(fx: &Value, uri: &str, body: &[u8]) -> (StatusCode, Value) {
    let down = |name: &str| fx["down"] == name;
    let status = fx["failStatus"].as_u64().unwrap_or(500) as u16;
    let fail = (StatusCode::from_u16(status).unwrap(), Value::Null);
    if uri.starts_with("/transactions/") {
        if down("horizon") {
            return fail;
        }
        return if uri.contains("/operations") {
            (
                StatusCode::OK,
                json!({"_embedded": {"records": fx["operations"]}}),
            )
        } else {
            (StatusCode::OK, fx["transaction"].clone())
        };
    }
    if uri.starts_with("/v2/messages/27") {
        if down("iris") {
            return fail;
        }
        let messages = match &fx["iris"] {
            Value::Array(many) => many.clone(),
            one => vec![one.clone()],
        };
        return (StatusCode::OK, json!({"messages": messages}));
    }
    let archive = uri.starts_with("/archive");
    if down("rpc") {
        return fail;
    }
    let call: Value = serde_json::from_slice(body).unwrap();
    let param = &call["params"][0];
    let result = match call["method"].as_str().unwrap() {
        "eth_chainId" => match fx[if archive { "archiveChainId" } else { "chainId" }].as_str() {
            Some("error") => return fail,
            other => json!(other.unwrap_or("0xaa36a7")),
        },
        "eth_getBlockByNumber" if param == "finalized" => {
            json!({"number": format!("0x{:x}", fx["finalized"].as_u64().unwrap())})
        }
        "eth_getBlockByNumber" => json!({"hash": fx["blocks"][param.as_str().unwrap()]}),
        "eth_call" => {
            let data = param["data"].as_str().unwrap();
            let name = [
                ("sourceTreasury", "sourceTreasury()"),
                ("referenceDeposit", "referenceDeposit()"),
                ("token", "token()"),
                ("transmitter", "transmitter()"),
                ("capacity", "capacity()"),
                ("claims", "claims(bytes32)"),
                ("credits", "credits(bytes32)"),
            ]
            .into_iter()
            .find(|(_, sig)| data.starts_with(&keccak(sig)[..10]))
            .unwrap()
            .0;
            // Like the vault, an unknown digest has no claim.
            let digest = fx["receipts"].to_string();
            if name == "claims" && !digest.contains(&data[10..]) {
                json!(format!("0x{}", word(0).repeat(6)))
            } else {
                fx["views"][name].clone()
            }
        }
        "eth_getTransactionReceipt" if down("receipts") || (fx["pruned"] == true && !archive) => {
            Value::Null
        }
        "eth_getTransactionReceipt" => fx["receipts"][param.as_str().unwrap()].clone(),
        "eth_getLogs" if down("logs") || (fx["pruned"] == true && !archive) => {
            return (
                StatusCode::OK,
                json!({"error": {"code": 4444, "message": "pruned history unavailable"}}),
            )
        }
        "eth_getLogs" => {
            let (from, to) = (
                quantity(&param["fromBlock"]).unwrap(),
                quantity(&param["toBlock"]).unwrap(),
            );
            // The free archive host refuses wide ranges.
            assert!(!archive || to - from < 100);
            json!(fx["logs"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|l| (from..=to).contains(&quantity(&l["blockNumber"]).unwrap()))
                .collect::<Vec<_>>())
        }
        other => panic!("unexpected {other}"),
    };
    (StatusCode::OK, json!({"result": result}))
}

async fn mock(fx: Value) -> Sources {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let fx = Arc::new(fx);
    let app = axum::Router::new().fallback(move |uri: Uri, body: axum::body::Bytes| {
        let fx = fx.clone();
        async move {
            let (status, value) = reply(&fx, &uri.to_string(), &body);
            (status, Json(value))
        }
    });
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    Sources::new(
        base.clone(),
        base.clone(),
        format!("{base}/rpc"),
        format!("{base}/archive"),
    )
}

async fn run(fx: Value) -> Value {
    receipt(&mock(fx).await, HASH).await
}

/// Any incomplete receipt carries no destination claim, amount or retry advice.
fn assert_stopped(r: &Value, completeness: &str) {
    assert_eq!(r["evidence"]["completeness"], completeness, "{r:#}");
    let next = r["nextAction"].as_str().unwrap();
    assert!(matches!(next, "WAIT" | "REVIEW_EVIDENCE"), "{next}");
    assert_eq!(
        r["application"],
        json!({"result": "UNKNOWN", "attempts": []}),
        "{r:#}"
    );
    assert_eq!(r["disposition"]["holder"], "UNKNOWN", "{r:#}");
    for (section, keys) in [
        (
            "disposition",
            &["claimState", "address", "amount", "txHash"][..],
        ),
        (
            "amounts",
            &["gross", "fee", "net", "deposited", "reclaimed"][..],
        ),
        (
            "binding",
            &[
                "digest",
                "vault",
                "target",
                "token",
                "beneficiary",
                "depositCap",
            ][..],
        ),
        ("eligibility", &["reclaimAt"][..]),
        ("delivery", &["txHash"][..]),
    ] {
        for key in keys {
            assert!(r[section][key].is_null(), "{section}.{key}: {r:#}");
        }
    }
    // Only a pending receipt says how far delivery got.
    if completeness != "PENDING" {
        assert_eq!(r["delivery"]["state"], "UNKNOWN", "{r:#}");
        assert!(r["delivery"]["nonce"].is_null(), "{r:#}");
    }
}

fn word(n: u128) -> String {
    format!("{n:064x}")
}

/// Rewrite one 32-byte word of the `claims` view.
fn set_claim(fx: &mut Value, index: usize, value: &str) {
    let mut data = fx["views"]["claims"].as_str().unwrap().to_owned();
    data.replace_range(2 + index * 64..2 + (index + 1) * 64, value);
    fx["views"]["claims"] = json!(data);
}

/// Overwrite message bytes starting at byte `offset`.
fn patch_message(item: &mut Value, offset: usize, hex_bytes: &str) {
    let mut m = item["message"].as_str().unwrap().to_owned();
    m.replace_range(2 + offset * 2..2 + offset * 2 + hex_bytes.len(), hex_bytes);
    item["message"] = json!(m);
}

/// Compare with a frozen receipt, apart from how and when the evidence was read.
async fn assert_golden(hash: &str, case: &str) {
    let mut got = receipt(&mock(captured(case)).await, hash).await;
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../spec/fixtures/public-settlement/{case}.json"));
    let want: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(got["evidence"]["completeness"], "COMPLETE", "{got:#}");
    for key in ["mode", "observedAt", "finalizedBlock"] {
        got["evidence"][key] = want["evidence"][key].clone();
    }
    assert_eq!(got, want, "{got:#}");
}

/// T02: five successful transactions, two rejections, zero credit, one 1.50 reclaim.
#[tokio::test]
async fn t02_recorded_drill_matches_the_frozen_receipt() {
    assert_golden(HASH, "recovered-rejection").await;
}

#[tokio::test]
async fn applied_payout_matches_the_frozen_receipt() {
    assert_golden(APPLIED, "applied").await;
}

/// A pruning primary (null receipts, refused log ranges) is covered by the archive host.
#[tokio::test]
async fn t06_pruned_primary_uses_the_archive_host() {
    let mut fx = drill();
    fx["pruned"] = json!(true);
    let got = run(fx).await;
    assert_eq!(got["evidence"]["completeness"], "COMPLETE", "{got:#}");
    assert_eq!(got["amounts"]["reclaimed"], "1500000");

    // No host has the receipt: unknown, never "not minted".
    let mut fx = drill();
    fx["down"] = json!("receipts");
    let got = run(fx.clone()).await;
    assert_stopped(&got, "UNAVAILABLE");
    fx["views"]["claims"] = json!(format!("0x{}", word(0).repeat(6)));
    assert_stopped(&run(fx).await, "UNAVAILABLE");
}

/// T02/T08: repeated, reordered, removed and foreign logs never change totals.
#[tokio::test]
async fn t02_log_noise_leaves_totals_unchanged() {
    let clean = run(drill()).await;
    let mut fx = drill();
    let logs = fx["logs"].as_array().unwrap().clone();
    let mut noisy: Vec<Value> = logs.iter().rev().cloned().collect();
    noisy.extend(logs.clone());
    let mut removed = logs[3].clone();
    removed["removed"] = json!(true);
    removed["logIndex"] = json!("0x999");
    let mut foreign = logs[3].clone();
    foreign["address"] = json!("0x0000000000000000000000000000000000000001");
    foreign["logIndex"] = json!("0x998");
    noisy.extend([removed, foreign]);
    fx["logs"] = json!(noisy);
    let got = run(fx).await;
    for key in ["amounts", "application", "disposition", "nextAction"] {
        assert_eq!(got[key], clean[key], "{key}");
    }
    assert_eq!(got["amounts"]["reclaimed"], "1500000");
}

/// T06: several messages for one hash are selected by evidence, never by position.
#[tokio::test]
async fn t06_multiple_circle_messages() {
    let mut fx = drill();
    let good = fx["iris"].clone();
    let mut elsewhere = good.clone();
    patch_message(&mut elsewhere, 108 + 12, &"11".repeat(20));
    let mut waiting = good.clone();
    waiting["status"] = json!("pending_confirmations");
    fx["iris"] = json!([waiting, elsewhere, good]);
    let got = run(fx.clone()).await;
    assert_eq!(got["evidence"]["completeness"], "COMPLETE", "{got:#}");
    assert_eq!(got["amounts"]["reclaimed"], "1500000");

    fx["iris"] = json!([good, good]);
    assert_stopped(&run(fx).await, "AMBIGUOUS");
}

/// T05: wrong vault, nonce, amount, beneficiary, digest, net, token movement or terminal event.
#[tokio::test]
async fn t05_mismatched_evidence_never_verifies() {
    type Case = (&'static str, &'static str, fn(&mut Value));
    let cases: [Case; 12] = [
        (
            "second log at one position, another transaction",
            "CONTRADICTORY",
            |fx| {
                let mut twin = fx["logs"][1].clone();
                twin["transactionHash"] = json!(format!("0x{}", "ab".repeat(32)));
                fx["logs"].as_array_mut().unwrap().push(twin);
            },
        ),
        ("unknown vault", "UNSUPPORTED", |fx| {
            patch_message(&mut fx["iris"], 108 + 12, &"11".repeat(20))
        }),
        ("nonce not the attested one", "CONTRADICTORY", |fx| {
            patch_message(&mut fx["iris"], 12, &"22".repeat(32))
        }),
        (
            "decimals: burn differs from message",
            "CONTRADICTORY",
            |fx| fx["operations"][0]["asset_balance_changes"][1]["amount"] = json!("15.0000000"),
        ),
        ("wrong claim beneficiary", "CONTRADICTORY", |fx| {
            set_claim(fx, 0, &format!("{:0>64}", "11".repeat(20)))
        }),
        ("wrong fee: claim net differs", "CONTRADICTORY", |fx| {
            set_claim(fx, 2, &word(1_499_999))
        }),
        (
            "hook digest the vault never funded",
            "CONTRADICTORY",
            |fx| {
                patch_message(&mut fx["iris"], 376 + 4, &"33".repeat(32));
            },
        ),
        ("hook target is not the vault's", "CONTRADICTORY", |fx| {
            patch_message(&mut fx["iris"], 376 + 56, &"44".repeat(20))
        }),
        ("mint without this nonce", "CONTRADICTORY", |fx| {
            let tx = fx["iris"]["destinationMintTxHash"]
                .as_str()
                .unwrap()
                .to_owned();
            fx["receipts"][&tx]["logs"] = json!([]);
        }),
        ("reclaim without a token transfer", "CONTRADICTORY", |fx| {
            let tx = fx["logs"][3]["transactionHash"]
                .as_str()
                .unwrap()
                .to_owned();
            fx["receipts"][&tx]["logs"] = json!([]);
        }),
        ("applied and reclaimed", "CONTRADICTORY", |fx| {
            let mut applied = fx["logs"][3].clone();
            applied["topics"] = json!([
                keccak("Applied(bytes32,uint32,uint256)"),
                applied["topics"][1]
            ]);
            applied["data"] = json!(format!("0x{}{}", word(3), word(1_500_000)));
            applied["logIndex"] = json!("0x999");
            fx["logs"].as_array_mut().unwrap().push(applied);
        }),
        (
            "claim says spent, events say reclaimed",
            "CONTRADICTORY",
            |fx| set_claim(fx, 5, &word(3)),
        ),
    ];
    for (name, completeness, tamper) in cases {
        let mut fx = drill();
        tamper(&mut fx);
        let got = run(fx).await;
        assert_eq!(
            got["evidence"]["completeness"], completeness,
            "{name}: {got:#}"
        );
        assert_stopped(&got, completeness);
    }
}

/// T05: an RPC for another network is never read as evidence.
#[tokio::test]
async fn t05_wrong_network_rpc_is_refused() {
    for host in ["chainId", "archiveChainId"] {
        let mut fx = drill();
        fx[host] = json!("0x1");
        assert_stopped(&run(fx).await, "UNAVAILABLE");
    }
    // An archive host that will not say its network is not read; the primary still serves.
    let mut fx = drill();
    fx["archiveChainId"] = json!("error");
    let got = run(fx).await;
    assert_eq!(got["evidence"]["completeness"], "COMPLETE", "{got:#}");
}

/// T06: outages, pruned history and missing events are uncertainty, not a payment verdict.
#[tokio::test]
async fn t06_partial_evidence() {
    for provider in ["horizon", "iris", "rpc", "logs"] {
        let mut fx = drill();
        fx["down"] = json!(provider);
        assert_stopped(&run(fx).await, "UNAVAILABLE");
    }
    // Facts proven before the failure stay.
    let mut fx = drill();
    fx["down"] = json!("logs");
    let got = run(fx).await;
    assert_eq!(got["source"]["status"], "BURNED");
    assert_eq!(got["source"]["amount"], "15000000");

    let mut fx = drill();
    fx["logs"].as_array_mut().unwrap().remove(1);
    assert_stopped(&run(fx).await, "UNAVAILABLE");

    let mut fx = drill();
    fx["iris"]["status"] = json!("pending_confirmations");
    assert_stopped(&run(fx).await, "PENDING");

    let mut fx = drill();
    fx["iris"] = json!([]);
    assert_stopped(&run(fx).await, "PENDING");
}

/// T06: a mint above the finalized head is pending, not delivered.
#[tokio::test]
async fn t06_unfinalized_mint() {
    let mut fx = drill();
    fx["finalized"] = json!(12_404_000);
    fx["views"]["claims"] = json!(format!("0x{}", word(0).repeat(6)));
    let got = run(fx).await;
    assert_stopped(&got, "PENDING");
    assert_eq!(got["delivery"]["state"], "ATTESTED");
}

/// Funded, rejected, deposited and withdrawn claims from the same evidence.
#[tokio::test]
async fn states_before_and_after_the_drill() {
    let claim = |state: u128, attempts: u128, logs: usize| {
        let mut fx = drill();
        set_claim(&mut fx, 4, &word(attempts));
        set_claim(&mut fx, 5, &word(state));
        fx["logs"].as_array_mut().unwrap().truncate(logs);
        fx
    };
    let funded = run(claim(1, 0, 1)).await;
    assert_eq!(funded["nextAction"], "WAIT", "{funded:#}");
    assert_eq!(funded["application"]["result"], "NOT_ATTEMPTED");
    // Funded at 1798131600 in the recorded claim, plus the vault's 86,400 seconds.
    assert_eq!(funded["eligibility"]["reclaimAt"], "2026-12-25T17:00:00Z");

    let rejected = run(claim(2, 2, 3)).await;
    assert_eq!(
        rejected["nextAction"], "BENEFICIARY_MAY_RETRY_OR_RECLAIM",
        "{rejected:#}"
    );
    assert_eq!(rejected["disposition"]["holder"], "VAULT");

    let mut fx = claim(3, 3, 3);
    let mut applied = fx["logs"][2].clone();
    applied["topics"][0] = json!(keccak("Applied(bytes32,uint32,uint256)"));
    applied["data"] = json!(format!("0x{}{}", word(3), word(1_500_000)));
    applied["logIndex"] = json!("0x999");
    fx["logs"].as_array_mut().unwrap().push(applied);
    let beneficiary = format!("{:0>64}", "06408059f448f2d12ad66e95e17d1411c34be296");
    fx["views"]["credits"] = json!(format!("0x{beneficiary}{}{}", word(1_500_000), word(0)));
    let done = run(fx.clone()).await;
    assert_eq!(done["nextAction"], "NONE", "{done:#}");
    assert_eq!(done["amounts"]["deposited"], "1500000");
    assert_eq!(done["disposition"]["holder"], "APPLICATION");

    fx["views"]["credits"] = json!(format!("0x{beneficiary}{}{}", word(1_500_000), word(1)));
    let withdrawn = run(fx).await;
    assert_eq!(withdrawn["application"]["result"], "DEPOSITED");
    assert_eq!(withdrawn["disposition"]["holder"], "BENEFICIARY");
}

/// A provider that throttles us is an outage too.
#[tokio::test]
async fn t06_throttled_provider_is_unavailable() {
    for provider in ["horizon", "iris", "rpc"] {
        let mut fx = drill();
        fx["down"] = json!(provider);
        fx["failStatus"] = json!(429);
        assert_stopped(&run(fx).await, "UNAVAILABLE");
    }
}

/// T06: a receipt whose block is no longer the canonical one (reorg) is not final.
#[tokio::test]
async fn t06_reorged_receipt_is_pending() {
    let fx = drill();
    for block in fx["blocks"].as_object().unwrap().keys() {
        let mut reorged = fx.clone();
        reorged["blocks"][block] = json!(format!("0x{}", word(1)));
        let got = run(reorged).await;
        // The rejected attempts' blocks are only read through the log query.
        if got["evidence"]["completeness"] != "COMPLETE" {
            assert_stopped(&got, "PENDING");
        }
    }
    let mut all = fx.clone();
    for hash in all["blocks"].as_object_mut().unwrap().values_mut() {
        *hash = json!(format!("0x{}", word(1)));
    }
    assert_stopped(&run(all).await, "PENDING");
}

/// An oversized or unreadable upstream answer is an outage, not an empty result.
#[tokio::test]
async fn oversized_upstream_body_is_unavailable() {
    let pad = "x".repeat(3 << 20);
    let mut fx = drill();
    fx["transaction"]["memo"] = json!(pad);
    assert_stopped(&run(fx).await, "UNAVAILABLE");
    let mut fx = drill();
    fx["iris"]["decodedMessage"] = json!(pad);
    assert_stopped(&run(fx).await, "UNAVAILABLE");
}

/// Hex case in a node's answer is not evidence of a mismatch.
#[tokio::test]
async fn topic_case_is_ignored() {
    let shout = |log: &mut Value| {
        for topic in log["topics"].as_array_mut().unwrap() {
            *topic = json!(format!("0x{}", topic.as_str().unwrap()[2..].to_uppercase()));
        }
    };
    let mut fx = drill();
    fx["logs"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .for_each(shout);
    for receipt in fx["receipts"].as_object_mut().unwrap().values_mut() {
        receipt["logs"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .for_each(shout);
    }
    let got = run(fx).await;
    assert_eq!(got["evidence"]["completeness"], "COMPLETE", "{got:#}");
    assert_eq!(got["amounts"]["reclaimed"], "1500000");
}

#[tokio::test]
async fn failed_burn_and_non_burn() {
    let mut fx = drill();
    fx["transaction"]["successful"] = json!(false);
    let got = run(fx).await;
    assert_eq!(got["source"]["status"], "FAILED");
    assert_eq!(got["nextAction"], "NONE");

    let mut fx = drill();
    fx["operations"][0]["asset_balance_changes"] = json!([]);
    let got = run(fx).await;
    assert_stopped(&got, "UNSUPPORTED");
    assert!(got["route"].is_null());
}

#[tokio::test]
async fn concurrent_lookups_are_capped() {
    let sources = mock(drill()).await;
    let slots = sources.slots.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://{}/api/v1/public/settlements/{HASH}",
        listener.local_addr().unwrap()
    );
    let app = routes_with(sources).with_state(AppState {
        auth: crate::auth::AuthState::local_default(),
        backend: None,
    });
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let get = || {
        reqwest::Client::new()
            .get(&url)
            .header("x-real-ip", "203.0.113.78")
            .send()
    };
    let busy = slots
        .try_acquire_many(MAX_LOOKUPS_IN_FLIGHT as u32)
        .unwrap();
    assert_eq!(get().await.unwrap().status().as_u16(), 429);
    drop(busy);
    assert_eq!(get().await.unwrap().status().as_u16(), 200);
}

#[tokio::test]
async fn anonymous_route_validates_and_rate_limits() {
    async fn serve(app: axum::Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        base
    }
    async fn call(base: &str, hash: &str) -> u16 {
        reqwest::Client::new()
            .get(format!("{base}/api/v1/public/settlements/{hash}"))
            .header("x-real-ip", "203.0.113.77")
            .send()
            .await
            .unwrap()
            .status()
            .as_u16()
    }
    // The full router, with no session: the route is wired and anonymous.
    let full = serve(crate::router()).await;
    for bad in ["abc", &HASH.to_uppercase(), &format!("0x{}", &HASH[2..])] {
        assert_eq!(call(&full, bad).await, 400, "{bad}");
    }
    let mut fx = drill();
    fx["transaction"]["successful"] = json!(false);
    let app = serve(routes_with(mock(fx).await).with_state(AppState {
        auth: crate::auth::AuthState::local_default(),
        backend: None,
    }))
    .await;
    for _ in 0..20 {
        assert_eq!(call(&app, HASH).await, 200);
    }
    assert_eq!(call(&app, HASH).await, 429);
}
