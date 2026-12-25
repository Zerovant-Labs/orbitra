//! B03-service: intent evaluate and prepare through the router, over Postgres, on two instances.
use super::b07_tests::{env, hex32, invoice, iso, uid, Env, NOW};
use crate::treasury::{
    AccountRow, IntentAggregate, PolicyRow, QuoteRow, SEPOLIA_USDC_ASSET_ID as SEPOLIA,
    STELLAR_USDC_ASSET_ID as STELLAR,
};
use ed25519_dalek::{Signer, SigningKey};
use orbitra_rail_common::{
    AccountBinding, Action, BoundIntent, Intent, NetworkId, PolicyState, PolicyVersion, Quote,
    RouteId, Rules, Status,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const ROUTE: &str = "cctp-sepolia-stellar-usdc-v1";
const BENEF: &str = "GAAZI4TCR3TY5OJHCTJC2A4QSY6CJWJH5IAJTGKIN2ER7LBNVKOCCWN7";

/// Put intent `k` for `gross` atoms into both instances and the database.
pub(super) async fn intent(
    e: &Env,
    tag: u32,
    k: u32,
    gross: u128,
    status: Status,
) -> (String, String) {
    intent_by(e, tag, k, gross, status, &e.admin_id).await
}

/// `intent` with a chosen proposer.
pub(super) async fn intent_by(
    e: &Env,
    tag: u32,
    k: u32,
    gross: u128,
    status: Status,
    proposer: &str,
) -> (String, String) {
    let (id, quote_id, policy_id) = (uid(tag, 400 + k), uid(tag, 500 + k), uid(tag, 600));
    let nonce = crate::auth::sha256(id.as_bytes());
    let quote = Quote {
        capacity: None,
        id: quote_id.clone(),
        org_id: e.org.clone(),
        treasury_id: e.tre.clone(),
        account_id: uid(tag, 700),
        route: RouteId::CctpSepoliaStellarUsdcV1,
        asset: SEPOLIA.into(),
        gross: gross.to_string(),
        beneficiary: BENEF.into(),
        action: Action::Transfer,
        destination_asset: STELLAR.into(),
        fee: "0".into(),
        fee_cap: "0".into(),
        native_asset: "eip155:11155111/native/ETH".into(),
        native_cap: "100000".into(),
        minimum: "1".into(),
        expires_at: iso(NOW + 3600),
        snapshot: hex32(&[0xaa; 32]),
    };
    let quote_hash = crate::intents::compute_quote_hash(&quote);
    // What creation would bind, so the reload from the database accepts it.
    let bound = {
        let s = e.backends[0].store.read().unwrap();
        let t = &s.treasuries[&e.tre].treasury;
        BoundIntent {
            epoch: [0x11; 32],
            org: [0x22; 16],
            treasury: t.contract.clone(),
            network_hash: [0x33; 32],
            version: 1,
            policy_hash: [0x44; 32],
            proposer: BENEF.into(),
            grant_id: [0; 32],
            route: crate::treasury::route_code(&quote.route),
            chain_id: 11_155_111,
            source_asset: SEPOLIA.into(),
            destination_asset: STELLAR.into(),
            gross: gross as i128,
            beneficiary: crate::intents::bound_beneficiary(BENEF),
            action: crate::treasury::action_code(&quote.action),
            handler: [0; 20],
            minimum: 1,
            fee_cap: 0,
            native_cap: 100_000,
            quote_hash: crate::treasury::parse_hex32(&quote_hash).unwrap(),
            nonce,
            deadline: NOW + 3600,
        }
    };
    let digest = crate::intents::compute_intent_digest(&bound);
    for b in &e.backends {
        let mut s = b.store.write().unwrap();
        let row_no = s.alloc_row_no();
        s.policies.entry(policy_id.clone()).or_insert(PolicyRow {
            row_no,
            revision: 1,
            policy: PolicyVersion {
                id: policy_id.clone(),
                org_id: e.org.clone(),
                treasury_id: e.tre.clone(),
                version: 1,
                rules: Rules {
                    start: iso(NOW - 3600),
                    end: iso(NOW + 86_400),
                    asset: SEPOLIA.into(),
                    routes: vec![RouteId::CctpSepoliaStellarUsdcV1],
                    beneficiaries: vec![
                        BENEF.into(),
                        "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4".into(),
                    ],
                    actions: vec![Action::Transfer],
                    per_intent: "1000000000".into(),
                    daily: "1000000000".into(),
                    exposure: "1000000000".into(),
                    fee_cap: "10000".into(),
                    // Room for a live quote made through the API.
                    native_cap: "1000000000000000000".into(),
                    minimum: "1".into(),
                    threshold: 1,
                    approvers: vec![],
                },
                digest: hex32(&[0x44; 32]),
                state: PolicyState::Active,
            },
        });
        let row_no = s.alloc_row_no();
        s.accounts.entry(uid(tag, 700)).or_insert(AccountRow {
            linked_by: None,
            row_no,
            binding: AccountBinding {
                id: uid(tag, 700),
                org_id: e.org.clone(),
                treasury_id: e.tre.clone(),
                network: NetworkId::Eip15511155111,
                address: format!("0x{:032x}{tag:08x}", std::process::id()),
                verified_at: iso(NOW),
                enabled: true,
            },
        });
        let row_no = s.alloc_row_no();
        s.quotes.insert(
            quote_id.clone(),
            QuoteRow {
                row_no,
                quote_hash: quote_hash.clone(),
                account_network: NetworkId::Eip15511155111,
                quote: quote.clone(),
            },
        );
        let row_no = s.alloc_row_no();
        s.intents.insert(
            id.clone(),
            IntentAggregate {
                row_no,
                intent: Intent {
                    id: id.clone(),
                    org_id: e.org.clone(),
                    treasury_id: e.tre.clone(),
                    quote_id: quote_id.clone(),
                    policy_id: policy_id.clone(),
                    proposer_id: proposer.to_owned(),
                    nonce: hex32(&nonce),
                    digest: digest.clone(),
                    deadline: iso(NOW + 3600),
                    status: status.clone(),
                    revision: 1,
                },
                bound: bound.clone(),
                assisted_funding: false,
                transitions: Vec::new(),
                approvals: BTreeMap::new(),
                reservation: None,
                attempts: Vec::new(),
                chain_txs: Vec::new(),
                provider_message: None,
                receipt: None,
                dest_actions: Vec::new(),
                recovery_claims: Vec::new(),
                funded_at_secs: None,
                action_failed: false,
                last_action_attempt: 0,
                proposer_auth: None,
            },
        );
    }
    e.auth.seed_intent(&e.org, &e.tre, &id);
    e.pg.sync_from_backend(&e.backends[0]).await.expect("sync");
    (id, digest)
}

/// Returns the refusal reasons; empty = allowed.
async fn evaluate(e: &Env, b: bool, i: &(String, String)) -> Vec<String> {
    let path = format!("/api/v1/intents/{}/evaluate", i.0);
    let body = json!({"digest": i.1});
    let (st, v) = if b {
        e.post_b(&e.op, &path, body).await
    } else {
        e.post(&e.op, &path, body).await
    };
    assert_eq!(st, 200, "evaluate: {v}");
    if v["allowed"] == json!(true) {
        return Vec::new();
    }
    v["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.as_str().unwrap().to_owned())
        .collect()
}

async fn limits(e: &Env, list: &[(&str, &str, &str)]) {
    let list: Vec<Value> = list
        .iter()
        .map(|(s, k, c)| json!({"scope": s, "subject": k, "cap": c}))
        .collect();
    let (st, v) = e
        .post(&e.admin, &e.t("/risk/limits"), json!({"limits": list}))
        .await;
    assert_eq!(st, 201, "limits: {v}");
}

async fn observe(
    e: &Env,
    src: &(String, SigningKey),
    kind: &str,
    subject: &str,
    value: &str,
    at: u64,
) -> (u16, Value) {
    let msg = crate::b07::signed_message(
        b"orbitra/risk-observation/v1",
        &[&e.tre, kind, subject, value],
        at,
    );
    e.post(
        &e.op,
        &e.t("/risk/observations"),
        json!({"sourceId": src.0, "keyId": "k1", "kind": kind, "subject": subject, "value": value,
            "observedAt": iso(at), "signature": format!("0x{}", crate::auth::hex_lower(&src.1.sign(&msg).to_bytes()))}),
    )
    .await
}

fn has(reasons: &[String], prefix: &str) -> bool {
    reasons.iter().any(|r| r.starts_with(prefix))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b03_route_cap_holds_and_concurrency() {
    const TAG: u32 = 0x30;
    let e = env(TAG).await;
    let unresolved = intent(&e, TAG, 1, 22_000, Status::SubmissionUnknown).await;
    let nine = intent(&e, TAG, 2, 9_000, Status::AwaitingApproval).await;
    assert!(
        evaluate(&e, false, &nine).await.is_empty(),
        "not enrolled: not enforced"
    );

    let path = e.t("/risk/limits");
    let one = json!({"limits": [{"scope": "ROUTE", "subject": ROUTE, "cap": "30000"}]});
    assert_eq!(e.post(&e.op, &path, one.clone()).await.0, 403, "admin only");
    assert_eq!(e.post(&e.other, &path, one).await.0, 404, "foreign org");
    limits(&e, &[("ROUTE", "cctp-stellar-sepolia-usdc-v1", "30000")]).await;
    let another = intent(&e, TAG, 3, 9_000, Status::AwaitingApproval).await;
    assert!(has(
        &evaluate(&e, false, &another).await,
        "ROUTE_LIMIT_UNKNOWN"
    ));

    limits(&e, &[("ROUTE", ROUTE, "30000")]).await;
    let denied = intent(&e, TAG, 4, 9_000, Status::AwaitingApproval).await;
    let reasons = evaluate(&e, false, &denied).await;
    assert_eq!(
        reasons,
        [format!(
            "ROUTE_OUTSTANDING_CAP {ROUTE} used=22000 requested=9000 limit=30000"
        )]
    );
    let prepare = format!("/api/v1/intents/{}/prepare", denied.0);
    let (st, v) = e
        .post(
            &e.op,
            &prepare,
            json!({"digest": denied.1, "phase": "RESERVE"}),
        )
        .await;
    assert_eq!(st, 422, "prepare is checked again: {v}");
    assert!(v.to_string().contains("ROUTE_OUTSTANDING_CAP"), "{v}");

    // Room for one of eight: concurrent checks on two instances cannot both take it. `gate` is called
    // directly because the HTTP mutation gate would serialise requests inside one process.
    let mut racers = Vec::new();
    for k in 10..18 {
        racers.push(intent(&e, TAG, k, 5_000, Status::AwaitingApproval).await);
    }
    let mut tasks = Vec::new();
    for (n, r) in racers.iter().enumerate() {
        let (b, org, id) = (e.backends[n % 2].clone(), e.org.clone(), r.0.clone());
        tasks.push(tokio::spawn(async move {
            crate::b03::gate(&b, &org, &id, "EVALUATE", NOW, "t").await
        }));
    }
    let mut won = Vec::new();
    for (n, t) in tasks.into_iter().enumerate() {
        let reasons = t.await.expect("join").expect("gate");
        if reasons.is_empty() {
            won.push(n);
        } else {
            assert!(has(&reasons, "ROUTE_OUTSTANDING_CAP"), "{reasons:?}");
        }
    }
    assert_eq!(won.len(), 1, "exactly one takes the last room: {won:?}");
    let org = &e.org;
    let holds = format!("SELECT count(*) FROM orb_risk_hold WHERE org_id = '{org}'");
    assert_eq!(e.count(holds.clone()).await, 1);

    // The winner holds through a re-check; another instance sees the hold.
    let (winner, loser) = (&racers[won[0]], &racers[(won[0] + 1) % racers.len()]);
    assert!(evaluate(&e, true, winner).await.is_empty());
    assert_eq!(e.count(holds).await, 1, "a re-check takes no second hold");
    assert!(has(
        &evaluate(&e, true, loser).await,
        "ROUTE_OUTSTANDING_CAP"
    ));

    // Only proven resolution frees capacity. 5000 is held, so 30000 has room for 9000 only once the
    // 22000 is proven failed. The update follows the helper's sync, which would rewrite the status.
    let after = intent(&e, TAG, 7, 9_000, Status::AwaitingApproval).await;
    assert!(has(
        &evaluate(&e, false, &after).await,
        "ROUTE_OUTSTANDING_CAP"
    ));
    e.sql(format!(
        "UPDATE orb_intent SET status = 'FAILED_SOURCE' WHERE id = '{}'",
        unresolved.0
    ))
    .await;
    assert!(evaluate(&e, false, &after).await.is_empty());

    let (st, view) = e.get_b(&e.aud, &e.t("/risk")).await;
    assert_eq!(st, 200, "{view}");
    assert_eq!(
        view["exposure"]["routes"][0]["amount"],
        json!("14000"),
        "{view}"
    );
    assert!(!view["refusals"].as_array().unwrap().is_empty());
    assert_eq!(e.get(&e.other, &e.t("/risk")).await.0, 404);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b03_usd_caps_depeg_breaker_and_verdict() {
    const TAG: u32 = 0x31;
    let e = env(TAG).await;
    let a = e.source("oracle-a", "a", 11, json!({})).await;
    let b = e.source("oracle-b", "b", 12, json!({})).await;
    let twin = e.source("oracle-a2", "a", 13, json!({})).await;
    let caps = [
        ("ROUTE", ROUTE, "1000000000"),
        ("PROVIDER", "cctp", "100000000"),
        ("NETWORK", "stellar:testnet", "100000000"),
    ];
    limits(&e, &caps).await;
    // 99 USDC already dispatched through the provider.
    intent(&e, TAG, 1, 99_000_000, Status::Submitted).await;
    let i = intent(&e, TAG, 2, 2_000_000, Status::AwaitingApproval).await;
    assert!(has(&evaluate(&e, false, &i).await, "PRICE_UNKNOWN"));
    for s in [&a, &twin] {
        assert_eq!(
            observe(&e, s, "PRICE", SEPOLIA, "1000000", NOW).await.0,
            201
        );
    }
    assert_eq!(
        observe(&e, &a, "PRICE", SEPOLIA, "1000000", NOW).await.0,
        409,
        "duplicate"
    );
    let reasons = evaluate(&e, false, &i).await;
    assert!(
        reasons
            .iter()
            .any(|r| r.contains("InsufficientIndependentSources")),
        "correlated sources: {reasons:?}"
    );
    assert_eq!(
        observe(&e, &b, "PRICE", SEPOLIA, "1000000", NOW).await.0,
        201
    );
    let reasons = evaluate(&e, false, &i).await;
    assert_eq!(
        reasons,
        [
            "NETWORK_EXPOSURE_CAP stellar:testnet used=99000000 requested=2000000 limit=100000000",
            "PROVIDER_CEILING cctp used=99000000 requested=2000000 limit=100000000",
        ]
    );
    let small = intent(&e, TAG, 3, 1_000_000, Status::AwaitingApproval).await;
    assert!(
        evaluate(&e, false, &small).await.is_empty(),
        "exactly at the cap"
    );

    // A signed ALLOW never overrides a local denial; a DENY adds one; a nonce is used once.
    let verdict = |intent: &str, quote: u32, nonce: &str, kind: crate::b03::VerdictKind| {
        let mut v = crate::b03::Verdict {
            issuer: b.0.clone(),
            actor: e.admin_id.clone(),
            quote_id: uid(TAG, 500 + quote),
            nonce: nonce.into(),
            expires_at: NOW + 600,
            kind,
            signature: [0; 64],
        };
        v.signature = b.1.sign(&crate::b03::verdict_message(&v)).to_bytes();
        json!({"sourceId": b.0, "keyId": "k1", "intentId": intent, "actorId": v.actor, "quoteId": v.quote_id,
            "nonce": nonce, "verdict": if kind == crate::b03::VerdictKind::Allow { "ALLOW" } else { "DENY" },
            "expiresAt": iso(v.expires_at), "signature": format!("0x{}", crate::auth::hex_lower(&v.signature))})
    };
    use crate::b03::VerdictKind::{Allow, Deny};
    let path = e.t("/risk/verdicts");
    let allow = verdict(&i.0, 2, "n1", Allow);
    assert_eq!(e.post(&e.op, &path, allow.clone()).await.0, 201);
    assert!(has(&evaluate(&e, false, &i).await, "PROVIDER_CEILING"));
    assert_eq!(e.post(&e.op, &path, allow).await.0, 409, "replay");
    assert_eq!(
        e.post(&e.op, &path, verdict(&i.0, 3, "n2", Allow)).await.0,
        422,
        "other quote"
    );
    assert_eq!(
        e.post(&e.op, &path, verdict(&small.0, 3, "n3", Deny))
            .await
            .0,
        201
    );
    assert!(has(
        &evaluate(&e, false, &small).await,
        "EXTERNAL_VERDICT_DENY"
    ));

    // Stale prices are unknown again.
    limits(
        &e,
        &[
            ("ROUTE", ROUTE, "1000000000"),
            ("PROVIDER", "cctp", "1000000000"),
        ],
    )
    .await;
    let j = intent(&e, TAG, 4, 1_000, Status::AwaitingApproval).await;
    e.auth.set_fixed_now_secs(NOW + 61);
    assert!(evaluate(&e, false, &j)
        .await
        .iter()
        .any(|r| r.contains("Stale")));

    // Depeg: hold at 100 bps, three good samples 30 s apart, then a human acknowledgement.
    limits(&e, &[("ROUTE", ROUTE, "1000000000")]).await;
    let ack = e.t("/risk/depegs/ack");
    assert_eq!(
        observe(&e, &a, "PRICE", STELLAR, "990000", NOW + 61)
            .await
            .0,
        201
    );
    assert!(has(&evaluate(&e, false, &j).await, "DEPEG_HOLD"));
    for n in 1..=3 {
        assert_eq!(
            e.post(&e.op, &ack, json!({"asset": STELLAR})).await.0,
            409,
            "not recovered"
        );
        let at = NOW + 61 + 30 * n;
        e.auth.set_fixed_now_secs(at);
        assert_eq!(observe(&e, &a, "PRICE", STELLAR, "999000", at).await.0, 201);
    }
    assert!(
        has(&evaluate(&e, false, &j).await, "DEPEG_HOLD"),
        "needs the ack"
    );
    assert_eq!(e.post(&e.op, &ack, json!({"asset": STELLAR})).await.0, 200);
    assert!(evaluate(&e, false, &j).await.is_empty());

    // Breaker: three failed probes trip; quiet, three good probes and an admin reset close it.
    let t0 = NOW + 200;
    e.auth.set_fixed_now_secs(t0 + 3);
    for n in 0..3 {
        assert_eq!(observe(&e, &a, "PROBE", "cctp", "0", t0 + n).await.0, 201);
    }
    let k = intent(&e, TAG, 5, 1_000, Status::AwaitingApproval).await;
    assert!(has(&evaluate(&e, true, &k).await, "BREAKER_OPEN"));
    let reset = e.t("/risk/breakers/reset");
    let body = json!({"provider": "cctp", "reason": "provider recovered"});
    assert_eq!(
        e.post(&e.admin, &reset, body.clone()).await.0,
        409,
        "not quiet"
    );
    for n in 1..=3 {
        let at = t0 + 300 + n;
        e.auth.set_fixed_now_secs(at);
        assert_eq!(observe(&e, &a, "PROBE", "cctp", "1", at).await.0, 201);
    }
    assert!(
        has(&evaluate(&e, false, &k).await, "BREAKER_OPEN"),
        "needs the reset"
    );
    assert_eq!(e.post(&e.op, &reset, body.clone()).await.0, 403);
    assert_eq!(e.post(&e.admin, &reset, body).await.0, 200);
    assert!(evaluate(&e, false, &k).await.is_empty());
    let events = format!(
        "SELECT count(*) FROM orb_risk_event WHERE org_id = '{}'",
        e.org
    );
    assert!(
        e.count(events).await >= 10,
        "probes, trip, reset and depeg are recorded"
    );

    // A revoked key stops counting.
    let (st, v) = e
        .post(
            &e.admin,
            &e.t(&format!("/evidence/sources/{}/keys/k1/revoke", a.0)),
            json!({"effectiveAt": iso(t0), "reason": "compromised"}),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(observe(&e, &a, "PROBE", "cctp", "1", t0 + 303).await.0, 422);
    let (_, risk) = e.get(&e.admin, &e.t("/risk")).await;
    assert_eq!(risk["evidence"]["revokedKeys"], json!(1), "{risk}");
    assert_eq!(risk["evidence"]["sources"], json!(3), "{risk}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b03_supplier_exposure_spans_aliases_and_disputes() {
    const TAG: u32 = 0x32;
    let e = env(TAG).await;
    let (s1, i1) = invoice(&e, TAG, 1, "ACME  Ltd.", SEPOLIA, 6_000).await;
    let (_, i2) = invoice(&e, TAG, 2, "acme ltd", SEPOLIA, 5_000).await;
    e.sql(format!(
        "UPDATE orb_invoice SET state = 'DISPUTED' WHERE id = '{i1}'"
    ))
    .await;
    limits(
        &e,
        &[("ROUTE", ROUTE, "1000000"), ("SUPPLIER", &s1, "10000")],
    )
    .await;
    let pay = intent(&e, TAG, 1, 5_000, Status::AwaitingApproval).await;
    let (org, tre, owner, payee) = (&e.org, &e.tre, &e.admin_id, uid(TAG, 800));
    let supplier2 = uid(TAG, 102);
    e.sql(format!(
        "SELECT set_config('orbitra.org', '{org}', false);
         INSERT INTO orb_payee (id, org_id, treasury_id, supplier_id, version, network, asset, address, state, created_by)
           VALUES ('{payee}', '{org}', '{tre}', '{supplier2}', 1, 'stellar:testnet', '{STELLAR}', '{BENEF}', 'PROPOSED', '{owner}');
         INSERT INTO orb_allocation (id, org_id, treasury_id, invoice_id, payee_id, fact_id, leg_id, amount, state, created_by)
           VALUES ('{}', '{org}', '{tre}', '{i2}', '{payee}', '{}', '{}', 5000, 'HELD', '{owner}');",
        uid(TAG, 801),
        hex32(&[1; 32]),
        pay.1,
    ))
    .await;
    assert_eq!(
        evaluate(&e, false, &pay).await,
        ["SUPPLIER_EXPOSURE_CAP acme ltd used=11000 requested=0 limit=10000"]
    );
    e.sql(format!(
        "UPDATE orb_invoice SET state = 'PAID', outstanding = 0 WHERE id = '{i1}'"
    ))
    .await;
    assert!(evaluate(&e, false, &pay).await.is_empty());
}
