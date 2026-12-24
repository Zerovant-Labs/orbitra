//! B04-service: mandated orders through the router over Postgres, plus the dispatch gate.
use super::b03_tests::intent_by;
use super::b07_tests::{env, hex32, iso, login, uid, Env, Sess, NOW};
use crate::pg::BroadcastClaimOutcome;
use crate::treasury::{SEPOLIA_USDC_ASSET_ID as SEPOLIA, STELLAR_USDC_ASSET_ID as STELLAR};
use ed25519_dalek::{Signer, SigningKey};
use orbitra_rail_common::{Approval, ApprovalState, Role, RouteId, Status, User};
use serde_json::{json, Value};

const BENEF: &str = "GAAZI4TCR3TY5OJHCTJC2A4QSY6CJWJH5IAJTGKIN2ER7LBNVKOCCWN7";
const ROUTE: &str = "cctp-sepolia-stellar-usdc-v1";

fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes(&[n; 32])
}

fn sign(k: &SigningKey, msg: &str) -> String {
    k.sign(msg.as_bytes())
        .to_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// An agent user with a delegation on the treasury, known to both instances and the database.
pub(super) async fn agent(e: &Env, tag: u32) -> (String, Sess) {
    let id = uid(tag, 20);
    let seed = crate::auth::sha256(id.as_bytes());
    let wallet = stellar_strkey::ed25519::PublicKey(
        SigningKey::from_bytes(&seed).verifying_key().to_bytes(),
    )
    .to_string();
    let user = User {
        id: id.clone(),
        org_id: e.org.clone(),
        wallet: wallet.clone(),
        role: Role::Agent,
        enabled: true,
    };
    e.auth.seed_user(user.clone());
    for b in &e.backends {
        b.seed_user(user.clone());
    }
    e.auth
        .seed_delegation(&e.org, &e.tre, &uid(tag, 21), &id, true);
    e.pg.sync_from_backend(&e.backends[0]).await.expect("sync");
    let s = login(&e.auth, &e.org, &wallet).await;
    (id, s)
}

/// An intent proposed by `proposer` whose total debit is exactly `total`.
pub(super) async fn spend(
    e: &Env,
    tag: u32,
    k: u32,
    total: u128,
    proposer: &str,
) -> (String, String) {
    intent_by(e, tag, k, total, Status::AwaitingApproval, proposer).await
}

/// DISPATCH prepare with the intent passing every authorization check, so it reaches the mandate gate.
async fn dispatch(e: &Env, i: &(String, String)) -> (u16, Value) {
    crate::treasury::invalidate_org_refresh_cache(&e.org);
    e.backends[0].maybe_refresh_org(&e.auth, &e.org).await;
    {
        let mut s = e.backends[0].store.write().unwrap();
        let wallet = s.users[&e.admin_id].wallet.clone();
        let a = s.intents.get_mut(&i.0).unwrap();
        let policy = a.intent.policy_id.clone();
        a.approvals.insert(
            e.admin_id.clone(),
            Approval {
                id: uid(0xa9, 1),
                org_id: e.org.clone(),
                intent_id: i.0.clone(),
                user_id: e.admin_id.clone(),
                digest: i.1.clone(),
                state: ApprovalState::Approved,
                expiry: iso(NOW + 3000),
            },
        );
        s.policies.get_mut(&policy).unwrap().policy.rules.approvers = vec![wallet];
    }
    e.post_as_is(
        &e.op,
        &format!("/api/v1/intents/{}/prepare", i.0),
        json!({"digest": i.1, "phase": "DISPATCH"}),
    )
    .await
}

fn mandate_body(agent: &str, cap: &str) -> Value {
    json!({
        "agentUserId": agent, "asset": SEPOLIA, "cap": cap, "windowSecs": 100,
        "expiresAt": iso(NOW + 3000),
        "merchants": [
            {"alias": "acme", "recipient": BENEF, "verified": true},
            {"alias": "new", "recipient": BENEF, "verified": false},
            {"alias": "variant", "recipient": BENEF.to_lowercase(), "verified": true},
        ],
        "networks": ["eip155:11155111", "stellar:testnet"],
        "actions": ["TRANSFER"],
        "decisionKey": hex32(&key(7).verifying_key().to_bytes()),
    })
}

async fn mandate(e: &Env, body: Value) -> String {
    let (st, v) = e.post(&e.admin, &e.t("/mandates"), body).await;
    assert_eq!(st, 201, "{v}");
    v["mandateId"].as_str().unwrap().to_owned()
}

fn order_body(intent: &str, max: &str) -> Value {
    json!({"intentId": intent, "merchantAlias": "acme", "maxTotalDebit": max,
        "expiresAt": iso(NOW + 2000)})
}

async fn order(e: &Env, s: &Sess, m: &str, intent: &str, max: &str) -> (u16, Value) {
    e.post(
        s,
        &e.t(&format!("/mandates/{m}/orders")),
        order_body(intent, max),
    )
    .await
}

async fn held(e: &Env, s: &Sess, m: &str, intent: &str, max: &str) -> String {
    let (st, v) = order(e, s, m, intent, max).await;
    assert_eq!(st, 201, "{v}");
    assert_eq!(v["grantsAuthority"], false);
    v["orderId"].as_str().unwrap().to_owned()
}

async fn remaining(e: &Env, s: &Sess, m: &str) -> String {
    let (st, v) = e.get(s, &e.t(&format!("/mandates/{m}/allowance"))).await;
    assert_eq!(st, 200, "{v}");
    v["remaining"].as_str().unwrap().to_owned()
}

async fn release(e: &Env, s: &Sess, o: &str) -> (u16, Value) {
    e.post(s, &e.t(&format!("/mandate-orders/{o}/release")), json!({}))
        .await
}

#[allow(clippy::too_many_arguments)]
async fn decide(
    e: &Env,
    s: &Sess,
    (m, o): (&str, &str),
    actor: &str,
    digest: &str,
    verdict: &str,
    seq: u32,
    k: &SigningKey,
) -> (u16, Value) {
    let msg = format!("ORBITRA/MANDATE_DECISION/1\n{m}\n1\n{actor}\n{digest}\n{verdict}\n{seq}");
    e.post(
        s,
        &e.t(&format!("/mandate-orders/{o}/decision")),
        json!({"actor": actor, "ruleRevision": 1, "intentDigest": digest, "verdict": verdict,
            "seq": seq, "signature": sign(k, &msg)}),
    )
    .await
}

async fn gate(e: &Env, b: usize, intent: &str) -> Result<(), String> {
    crate::b04::gate_dispatch(&e.backends[b], &e.org, intent, e.auth.now_secs(), "t")
        .await
        .map_err(|x| x.body.message)
}

/// A stored DISPATCH preparation for `intent`, signed by nobody: only the claim is exercised.
async fn prepared(e: &Env, intent: &str) -> String {
    let id = e.auth.new_uuid();
    let mut tx = crate::b08::tx(&e.backends[0], &e.org, "t")
        .await
        .expect("tx");
    sqlx::query(
        "INSERT INTO orb_preparation (id, org_id, subject_id, phase, signer, network, nonce, digest, unsigned_bytes, \
         expires_at) VALUES ($1::uuid, $2::uuid, $3::uuid, 'DISPATCH', 'G', 'stellar:testnet', $1, '\\x00', '\\x00', \
         to_timestamp($4))",
    )
    .bind(&id)
    .bind(&e.org)
    .bind(intent)
    .bind((NOW + 3000) as i64)
    .execute(&mut *tx)
    .await
    .expect("preparation");
    tx.commit().await.expect("commit");
    id
}

async fn claim(e: &Env, prep: &str, now: u64) -> BroadcastClaimOutcome {
    e.pg.claim_broadcast_lease_tx(
        &e.org,
        prep,
        &e.admin_id,
        "G",
        "stellar:testnet",
        &hex32(&[0xf0; 32]),
        &hex32(&[0xf1; 32]),
        &e.auth.new_uuid(),
        30,
        &e.auth.new_uuid(),
        &e.auth.new_uuid(),
        &e.auth.new_uuid(),
        &hex32(&[0xf2; 32]),
        now,
    )
    .await
    .expect("claim")
}

fn code(v: &Value, want: &str) -> bool {
    v.to_string().contains(want)
}

#[tokio::test]
#[ignore = "needs ORBITRA_TEST_DATABASE_URL"]
async fn live_pg_b04_allowance_scope_binding_decision_and_gate() {
    const TAG: u32 = 0xb401;
    let e = env(TAG).await;
    let (who, ag) = agent(&e, TAG).await;
    let m = mandate(&e, mandate_body(&who, "1000")).await;

    // Only a human admin issues mandates.
    let (st, v) = e
        .post(&ag, &e.t("/mandates"), mandate_body(&who, "9999"))
        .await;
    assert_eq!(st, 403, "{v}");

    // AGT-03: alias, verification, recipient variant, then asset, network and action.
    let small = spend(&e, TAG, 1, 5, &who).await;
    for alias in ["other", "new", "variant"] {
        let mut body = order_body(&small.0, "5");
        body["merchantAlias"] = json!(alias);
        let (st, v) = e
            .post(&ag, &e.t(&format!("/mandates/{m}/orders")), body)
            .await;
        assert!(st == 422 && code(&v, "OUT_OF_SCOPE"), "{alias}: {v}");
    }
    for (field, value) in [
        ("asset", json!(STELLAR)),
        ("networks", json!(["eip155:11155111"])),
        ("actions", json!(["REFERENCE_DEPOSIT"])),
    ] {
        let mut body = mandate_body(&who, "1000");
        body[field] = value;
        let narrow = mandate(&e, body).await;
        let (st, v) = order(&e, &ag, &narrow, &small.0, "5").await;
        assert!(st == 422 && code(&v, "OUT_OF_SCOPE"), "{field}: {v}");
    }

    // A mandated agent cannot dispatch without an order, on the real prepare path.
    let (st, v) = dispatch(&e, &small).await;
    assert!(st == 422 && code(&v, "NO_MANDATED_ORDER"), "{st} {v}");

    // AGT-05: one atom over the ceiling, then consume once.
    let big = spend(&e, TAG, 2, 990, &who).await;
    let (st, v) = order(&e, &ag, &m, &big.0, "989").await;
    assert!(st == 422 && code(&v, "DEBIT_CEILING"), "{v}");
    let big_order = held(&e, &ag, &m, &big.0, "990").await;
    let (st, v) = order(&e, &ag, &m, &big.0, "990").await;
    assert!(st == 409 && code(&v, "ORDER_CONSUMED"), "{v}");

    // AGT-02: 990 of 1000 leaves 10; 11 is refused; a released hold restores room.
    assert_eq!(remaining(&e, &ag, &m).await, "10");
    let eleven = spend(&e, TAG, 3, 11, &who).await;
    let (st, v) = order(&e, &ag, &m, &eleven.0, "11").await;
    assert!(st == 422 && code(&v, "ALLOWANCE"), "{v}");
    let ten = spend(&e, TAG, 4, 10, &who).await;
    let ten_order = held(&e, &ag, &m, &ten.0, "10").await;
    let (st, v) = release(&e, &ag, &ten_order).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(remaining(&e, &ag, &m).await, "10");
    assert_eq!(release(&e, &ag, &ten_order).await.0, 409);
    assert!(gate(&e, 0, &ten.0)
        .await
        .unwrap_err()
        .contains("ORDER_DEAD"));

    // AGT-06: missing, forged and mismatched decisions fail closed.
    let ids = (m.as_str(), big_order.as_str());
    let good = key(7);
    assert!(gate(&e, 0, &big.0).await.unwrap_err().contains("NO_ALLOW"));
    for (actor, digest, k, want) in [
        (who.as_str(), big.1.as_str(), key(8), "BAD_SIGNATURE"),
        (
            e.admin_id.as_str(),
            big.1.as_str(),
            key(7),
            "DECISION_MISMATCH",
        ),
        (who.as_str(), ten.1.as_str(), key(7), "DECISION_MISMATCH"),
    ] {
        let (st, v) = decide(&e, &ag, ids, actor, digest, "ALLOW", 1, &k).await;
        assert!(st == 422 && code(&v, want), "{want}: {v}");
    }
    let (st, v) = decide(&e, &ag, ids, &who, &big.1, "HOLD", 2, &good).await;
    assert_eq!(st, 200, "{v}");
    assert!(gate(&e, 0, &big.0).await.unwrap_err().contains("NO_ALLOW"));
    let (st, v) = decide(&e, &ag, ids, &who, &big.1, "ALLOW", 1, &good).await;
    assert!(st == 409 && code(&v, "DECISION_STALE"), "replay: {v}");
    let (st, v) = decide(&e, &ag, ids, &who, &big.1, "ALLOW", 3, &good).await;
    assert_eq!(st, 200, "{v}");

    // Past the gate the hold is unresolved: not releasable, not blockable, and it outlives the window.
    gate(&e, 1, &big.0)
        .await
        .expect("gate on the other instance");
    gate(&e, 0, &big.0)
        .await
        .expect("re-prepare of the same intent");
    let (st, v) = release(&e, &e.admin, &big_order).await;
    assert!(st == 409 && code(&v, "HOLD_NOT_RELEASABLE"), "{v}");
    assert_eq!(
        decide(&e, &ag, ids, &who, &big.1, "BLOCK", 4, &good)
            .await
            .0,
        409
    );
    e.auth.set_fixed_now_secs(NOW + 500);
    assert_eq!(remaining(&e, &ag, &m).await, "10");
    // Proven completion ages out of the window.
    for b in &e.backends {
        let mut s = b.store.write().unwrap();
        s.intents.get_mut(&big.0).unwrap().intent.status = Status::Completed;
    }
    e.pg.sync_from_backend(&e.backends[0]).await.expect("sync");
    assert_eq!(remaining(&e, &ag, &m).await, "1000");

    // BLOCK frees a hold that never reached dispatch.
    let five = spend(&e, TAG, 5, 5, &who).await;
    let o = held(&e, &ag, &m, &five.0, "5").await;
    let (st, v) = decide(&e, &ag, (&m, &o), &who, &five.1, "BLOCK", 1, &good).await;
    assert!(st == 200 && v["state"] == "RELEASED", "{v}");

    // Revocation stops dispatch.
    let six = spend(&e, TAG, 6, 6, &who).await;
    let o = held(&e, &ag, &m, &six.0, "6").await;
    let (st, v) = decide(&e, &ag, (&m, &o), &who, &six.1, "ALLOW", 1, &good).await;
    assert_eq!(st, 200, "{v}");
    let revoke = e.t(&format!("/mandates/{m}/revoke"));
    assert_eq!(e.post(&ag, &revoke, json!({})).await.0, 403);
    assert_eq!(e.post(&e.admin, &revoke, json!({})).await.0, 200);
    assert!(gate(&e, 0, &six.0)
        .await
        .unwrap_err()
        .contains("MANDATE_REVOKED"));
}

#[tokio::test]
#[ignore = "needs ORBITRA_TEST_DATABASE_URL"]
async fn live_pg_b04_department_defense_and_machine_sequence() {
    const TAG: u32 = 0xb402;
    let e = env(TAG).await;
    let (who, ag) = agent(&e, TAG).await;

    // AGT-08: humans and the agent draw on one pool.
    let (st, v) = e
        .post(
            &e.admin,
            &e.t("/departments"),
            json!({"name": "ops", "asset": SEPOLIA, "limit": "100"}),
        )
        .await;
    assert_eq!(st, 201, "{v}");
    let d = v["departmentId"].as_str().unwrap().to_owned();
    let holds = e.t(&format!("/departments/{d}/holds"));
    let human = |r: u8, amount: &str| json!({"reference": hex32(&[r; 32]), "amount": amount});
    assert_eq!(e.post(&e.op, &holds, human(1, "80")).await.0, 201);
    assert_eq!(e.post(&ag, &holds, human(2, "1")).await.0, 403);

    let mut body = mandate_body(&who, "1000");
    body["departmentId"] = json!(d);
    let m = mandate(&e, body).await;
    // The last 20: human on one instance, agent on the other, exactly one wins.
    let last = spend(&e, TAG, 1, 20, &who).await;
    let orders = e.t(&format!("/mandates/{m}/orders"));
    let (h, a) = tokio::join!(
        e.post(&e.op, &holds, human(3, "20")),
        e.post_b(&ag, &orders, order_body(&last.0, "20")),
    );
    assert_eq!(
        [h.0 == 201, a.0 == 201].iter().filter(|w| **w).count(),
        1,
        "{h:?} {a:?}"
    );
    let (_, v) = e.get(&e.admin, &e.t(&format!("/departments/{d}"))).await;
    assert_eq!(v["remaining"], "0", "{v}");

    // AGT-13: signed epoch, strict sequence, fixed destination.
    let machine = key(9);
    let mut body = mandate_body(&who, "1000");
    body["machine"] = json!({"key": hex32(&machine.verifying_key().to_bytes()), "epoch": 4,
        "destination": BENEF});
    let mm = mandate(&e, body).await;
    let first = spend(&e, TAG, 2, 7, &who).await;
    let second = spend(&e, TAG, 3, 8, &who).await;
    let send = |epoch: i64, seq: i64, dest: &str, intent: &str, max: &str, k: &SigningKey| {
        let o = order_body(intent, max);
        let msg = format!(
            "ORBITRA/MANDATE_SEQ/1\n{mm}\n{epoch}\n{seq}\n{dest}\n{intent}\nacme\n{max}\n{}",
            iso(NOW + 2000)
        );
        json!({"epoch": epoch, "seq": seq, "destination": dest, "signature": sign(k, &msg),
            "order": o})
    };
    let path = e.t(&format!("/mandates/{mm}/machine-orders"));
    let (st, v) = order(&e, &ag, &mm, &first.0, "7").await;
    assert!(st == 422 && code(&v, "MACHINE_ONLY"), "{v}");
    for (body, want) in [
        (send(4, 1, BENEF, &first.0, "7", &key(8)), "BAD_SIGNATURE"),
        (send(3, 1, BENEF, &first.0, "7", &machine), "OLD_EPOCH"),
        (
            send(4, 1, "GOTHER", &first.0, "7", &machine),
            "DESTINATION_CHANGED",
        ),
        (send(4, 2, BENEF, &first.0, "7", &machine), "SEQUENCE_GAP"),
    ] {
        let (_, v) = e.post(&ag, &path, body).await;
        assert!(code(&v, want), "{want}: {v}");
    }
    let (st, v) = e
        .post(&ag, &path, send(4, 1, BENEF, &first.0, "7", &machine))
        .await;
    assert_eq!(st, 201, "{v}");
    let (st, again) = e
        .post_b(&ag, &path, send(4, 1, BENEF, &first.0, "7", &machine))
        .await;
    assert!(st == 200 && again["orderId"] == v["orderId"], "{again}");
    let (_, v) = e
        .post(&ag, &path, send(4, 1, BENEF, &second.0, "8", &machine))
        .await;
    assert!(code(&v, "SEQUENCE_REUSED"), "{v}");

    // AGT-12: only the named freeze, inside its TTL.
    let mut body = mandate_body(&who, "1000");
    body["defense"] = json!({"route": ROUTE, "trigger": "DEPEG", "ttlSecs": 60});
    let dm = mandate(&e, body).await;
    let defend = e.t(&format!("/mandates/{dm}/defense"));
    let freeze = |route: &str, trigger: &str| json!({"action": "FREEZE_ROUTE", "route": route, "trigger": trigger});
    for body in [
        json!({"action": "PAYOUT"}),
        json!({"action": "UNPAUSE"}),
        json!({"action": "CHANGE_OWN_MANDATE"}),
        freeze("oft-stellar-sepolia-orblz-v1", "DEPEG"),
        freeze(ROUTE, "OTHER"),
    ] {
        let (st, v) = e.post(&ag, &defend, body).await;
        assert!(st == 422 && code(&v, "DEFENSE_REFUSED"), "{v}");
    }
    let human_intent = spend(&e, TAG, 4, 9, &e.admin_id.clone()).await;
    gate(&e, 0, &human_intent.0).await.expect("not frozen yet");
    let (st, v) = e.post(&ag, &defend, freeze(ROUTE, "DEPEG")).await;
    assert_eq!(st, 200, "{v}");
    assert!(gate(&e, 1, &human_intent.0)
        .await
        .unwrap_err()
        .contains("ROUTE_FROZEN"));
    // A preparation issued before the freeze cannot be broadcast.
    let prep = prepared(&e, &human_intent.0).await;
    assert!(matches!(
        claim(&e, &prep, NOW).await,
        BroadcastClaimOutcome::Frozen
    ));
    assert!(matches!(
        claim(&e, &prep, NOW + 61).await,
        BroadcastClaimOutcome::Claimed { .. }
    ));
    e.auth.set_fixed_now_secs(NOW + 61);
    gate(&e, 0, &human_intent.0).await.expect("freeze expired");
    let (st, v) = e.post(&ag, &defend, freeze(ROUTE, "DEPEG")).await;
    assert!(
        st == 422 && code(&v, "DEFENSE_REFUSED"),
        "grant expired: {v}"
    );

    // Another organization sees nothing.
    let (st, _) = e
        .get(&e.other, &e.t(&format!("/mandates/{dm}/allowance")))
        .await;
    assert_eq!(st, 404);
}

/// Reload the organization from the database on instance `b` and return what it holds.
async fn reloaded(e: &Env, id: &str) -> orbitra_rail_common::BoundIntent {
    e.backends[1].store.write().unwrap().intents.remove(id);
    crate::treasury::invalidate_org_refresh_cache(&e.org);
    e.backends[1].maybe_refresh_org(&e.auth, &e.org).await;
    e.backends[1].store.read().unwrap().intents[id]
        .bound
        .clone()
}

async fn assisted(e: &Env, id: &str) -> bool {
    reloaded(e, id).await;
    e.backends[1].store.read().unwrap().intents[id].assisted_funding
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs ORBITRA_TEST_DATABASE_URL"]
async fn live_pg_b04_bound_intent_survives_reload() {
    const TAG: u32 = 0xb403;
    let e = env(TAG).await;
    let (who, ag) = agent(&e, TAG).await;
    // Seeds the policy and source account.
    spend(&e, TAG, 1, 5, &who).await;
    let grant = hex32(&[0x35; 32]);
    e.backends[0].seed_delegation(
        orbitra_rail_common::Delegation {
            id: uid(TAG, 21),
            org_id: e.org.clone(),
            treasury_id: e.tre.clone(),
            user_id: who.clone(),
            route: RouteId::CctpSepoliaStellarUsdcV1,
            asset: SEPOLIA.into(),
            cap: "1000000".into(),
            expires_at: iso(NOW + 3000),
            revoked: false,
        },
        grant.clone(),
    );
    e.pg.sync_from_backend(&e.backends[0]).await.expect("sync");

    for (session, nonce) in [(&e.op, [1u8; 32]), (&ag, [2u8; 32])] {
        let (st, q) = e
            .post(
                session,
                "/api/v1/quotes",
                json!({"treasuryId": e.tre, "accountId": uid(TAG, 700), "route": "cctp-sepolia-stellar-usdc-v1",
                    "asset": SEPOLIA, "gross": "100000", "beneficiary": "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4", "action": "TRANSFER"}),
            )
            .await;
        assert_eq!(st, 200, "{q}");
        let (st, i) = e
            .post(
                session,
                &e.t("/intents"),
                json!({"quoteId": q["id"], "policyId": uid(TAG, 600), "nonce": hex32(&nonce)}),
            )
            .await;
        assert_eq!(st, 201, "{i}");
        let id = i["id"].as_str().unwrap();
        let created = e.backends[0].store.read().unwrap().intents[id]
            .bound
            .clone();
        assert_eq!(reloaded(&e, id).await, created);
        // A new row keeps its funding mode across a reload; an unknown one is not assisted.
        let copy = uid(TAG, 900 + u32::from(nonce[0]));
        {
            let mut s = e.backends[0].store.write().unwrap();
            let mut agg = s.intents[id].clone();
            agg.intent.id = copy.clone();
            // One intent per quote, so the copy needs its own.
            let mut quote = s.quotes[&agg.intent.quote_id].clone();
            quote.quote.id = copy.clone();
            s.quotes.insert(copy.clone(), quote);
            agg.intent.quote_id = copy.clone();
            agg.intent.nonce = hex32(&[nonce[0] + 100; 32]);
            agg.intent.digest = hex32(&[nonce[0] + 120; 32]);
            agg.assisted_funding = true;
            agg.row_no = s.alloc_row_no();
            s.intents.insert(copy.clone(), agg);
        }
        e.pg.sync_from_backend(&e.backends[0]).await.expect("sync");
        assert!(assisted(&e, &copy).await);
        sqlx::query("UPDATE orb_intent SET assisted_funding = NULL WHERE id = $1::uuid")
            .bind(&copy)
            .execute(e.pg.pool())
            .await
            .unwrap();
        assert!(!assisted(&e, &copy).await);
        // The delegation the agent's grant points at survives too.
        assert_eq!(
            e.backends[1].store.read().unwrap().delegations[&uid(TAG, 21)].grant_id,
            grant
        );

        // A row without its binding, or with one the digest does not cover, carries no authority.
        let mut forged = created.clone();
        forged.gross += 1;
        for stored in [None, Some(serde_json::to_string(&forged).unwrap())] {
            sqlx::query("UPDATE orb_intent SET bound = $2 WHERE id = $1::uuid")
                .bind(id)
                .bind(stored)
                .execute(e.pg.pool())
                .await
                .unwrap();
            let got = reloaded(&e, id).await;
            assert_eq!(
                (got.grant_id, got.quote_hash, got.epoch, got.beneficiary),
                ([0; 32], [0; 32], [0; 32], [0; 20])
            );
            assert_eq!(got.gross, created.gross);
        }
    }
}
