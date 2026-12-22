//! B02 limits service: GOV-12/14/15/16/17/18 at the service layer, plus the narrowing lockout.

use super::*;
use crate::b01::tests::*;
use serde_json::json;

const DAY: u64 = SECONDS_PER_DAY;
const DIGEST: &str = "0x2222222222222222222222222222222222222222222222222222222222222222";

fn phase(intent: &str, phase: &str, gross: u128, at: u64) -> Phase {
    Phase {
        intent_id: intent.to_owned(),
        phase: phase.to_owned(),
        asset: ASSET.to_owned(),
        gross,
        held: phase == "RESERVE",
        expires_at: None,
        ledger: "1".to_owned(),
        observed_at: at,
    }
}

#[test]
fn gov_12_13_windows_count_holds_once_and_exclude_the_left_edge() {
    let midnight = NOW - DAY / 2;
    let rows = [
        phase("h", "RESERVE", 1, NOW),
        phase("edge", "DISPATCH", 10, NOW - DAY),
        phase("in", "DISPATCH", 100, NOW - DAY + 1),
        phase("today", "DISPATCH", 1000, midnight),
        phase("monday", "DISPATCH", 10_000, midnight - 4 * DAY),
        phase("first", "DISPATCH", 100_000, midnight - 17 * DAY),
        phase("november", "DISPATCH", 1_000_000, midnight - 18 * DAY),
    ];
    assert_eq!(
        usage(&rows, ASSET, "", NOW),
        Some(Usage {
            held: 1,
            rolling: 1101,
            day: 1001,
            week: 11_111,
            month: 111_111,
            total: 1_111_111
        })
    );
    // The intent being forecast is not counted against itself.
    assert_eq!(usage(&rows, ASSET, "h", NOW).expect("usage").held, 0);
    assert_eq!(usage(&rows, "other", "", NOW), Some(Usage::default()));
}

#[test]
fn partial_spend_is_never_reported_as_current_or_zero() {
    assert_eq!(partial(0)["lastObserved"], Value::Null);
    let v = partial(5);
    assert_eq!(v["status"], "UNKNOWN");
    assert_eq!(v["value"], Value::Null);
    assert_eq!(v["lastObserved"]["atLeast"], "5");
}

#[test]
fn gov_14_one_identity_per_alias_and_contract_field_order() {
    use stellar_xdr::curr::{Limits, ReadXdr, ScVal};
    let id = |n: u8| format!("0x{}", format!("{n:02x}").repeat(32));
    let group = |i: u8, aliases: &[&str]| Group {
        id: id(i),
        aliases: aliases.iter().map(|a| (*a).to_owned()).collect(),
    };
    let ok = limits_sc(100, &[group(1, &[EVM])], 0, 0, 0, 0, "t").expect("limits");
    let ScVal::Map(Some(map)) = ScVal::from_xdr(&ok, Limits::none()).expect("xdr") else {
        panic!("not a map")
    };
    let keys: Vec<_> = map.0.iter().map(|e| format!("{:?}", e.key)).collect();
    let want = [
        "groups",
        "monthly",
        "payee_cap",
        "risk_at",
        "risk_quorum",
        "weekly",
    ];
    assert_eq!(keys.len(), want.len());
    for (k, w) in keys.iter().zip(want) {
        assert!(k.contains(&format!("({w})")), "{k} {w}");
    }
    assert!(limits_sc(100, &[], 0, 0, 0, 0, "t").is_err());
    assert!(limits_sc(100, &[group(1, &[EVM]), group(2, &[EVM])], 0, 0, 0, 0, "t").is_err());
    assert!(limits_sc(100, &[group(1, &[])], 0, 0, 0, 0, "t").is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn gov_10_nobody_narrows_themselves_and_one_admin_stays_able_to_write() {
    let treasury = "00000000-0000-4000-8000-0000000000bb";
    let (auth, _) = seeded();
    auth.seed_treasury(ORG_A, treasury);
    let addr = serve(auth, None).await;
    let one = Session::login(addr, ORG_A, &wallet(1)).await;
    let two = Session::login(addr, ORG_A, &wallet(2)).await;
    let member = |u: &str| format!("/api/v1/treasuries/{treasury}/members/{u}");
    let narrow = json!({"role": "AUDITOR"});
    let (p1, p2) = (member(ADMIN_A), member(ADMIN_A2));
    assert_eq!(one.send("PUT", &p1, 1, narrow.clone()).await.status, 409);
    // Two admins narrowing each other at once: exactly one succeeds.
    let (a, b) = tokio::join!(
        one.send("PUT", &p2, 2, narrow.clone()),
        two.send("PUT", &p1, 3, narrow.clone())
    );
    let mut got = [a.status, b.status];
    got.sort_unstable();
    assert_eq!(got, [200, 403], "{} {}", a.body, b.body);
    // The winner can undo it.
    let (winner, path) = if a.status == 200 {
        (&one, p2)
    } else {
        (&two, p1)
    };
    assert_eq!(winner.send("DELETE", &path, 4, json!({})).await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b02_limits_preflight_and_proposals() {
    let live = Live::start("orbitra_live_b02").await;
    let (limits, preflight, proposals) = (
        live.path("limits"),
        live.path("limits/preflight"),
        live.path("limits/proposals"),
    );
    let admin = &live.admin;
    let t = &live.treasury;
    let w = wallet(1);

    let v = admin.get(&limits).await;
    assert_eq!(v.status, 200, "{}", v.body);
    for key in [
        "activePolicy",
        "pools",
        "payeeGroups",
        "weeklyLimit",
        "exceptions",
        "rollingWindow",
    ] {
        assert_eq!(v.body[key]["status"], "UNKNOWN", "{key}");
    }
    assert_eq!(v.body["usage"], json!({}));

    // Policy (perIntent 100, daily 100), a 60 hold and a 41 intent, as the indexer would leave them.
    let policy = "00000000-0000-4000-8000-000000000a01";
    let account = "00000000-0000-4000-8000-000000000a02";
    let rules = json!({"start": "2026-01-01T00:00:00Z", "end": "2027-01-01T00:00:00Z", "asset": ASSET,
        "routes": ["cctp-stellar-sepolia-usdc-v1"], "beneficiaries": [EVM], "actions": ["TRANSFER"],
        "perIntent": "100", "daily": "100", "exposure": "10000", "feeCap": "1", "nativeCap": "1",
        "minimum": "1", "threshold": 1, "approvers": [w]});
    live.sql(&format!(
        "INSERT INTO orb_policy_version (id, org_id, treasury_id, version, rules, digest, state) \
         VALUES ('{policy}', '{ORG_A}', '{t}', 1, '{rules}', '{DIGEST}', 'ACTIVE'); \
         INSERT INTO orb_account_binding (id, org_id, treasury_id, network, address, verified_at, enabled) \
         VALUES ('{account}', '{ORG_A}', '{t}', 'stellar:testnet', '{w}', now(), true)"
    ))
    .await;
    let intent = |n: u32| format!("00000000-0000-4000-8000-000000000b{n:02}");
    for (n, gross) in [(1, 60), (2, 41), (3, 40), (4, 101)] {
        let (i, q, hash) = (
            intent(n),
            format!("00000000-0000-4000-8000-000000000c{n:02}"),
            format!("0x{n:064x}"),
        );
        live.sql(&format!(
            "INSERT INTO orb_quote (id, org_id, treasury_id, account_id, route, asset, gross, beneficiary, action, \
               destination_asset, fee, fee_cap, native_asset, native_cap, minimum, expires_at, snapshot) \
             VALUES ('{q}', '{ORG_A}', '{t}', '{account}', 'cctp-stellar-sepolia-usdc-v1', '{ASSET}', {gross}, '{EVM}', \
               'TRANSFER', '{ASSET}', 0, 1, 'XLM', 1, 1, now(), '{hash}'); \
             INSERT INTO orb_intent (id, org_id, treasury_id, quote_id, policy_id, proposer_id, nonce, digest, deadline, status, revision) \
             VALUES ('{i}', '{ORG_A}', '{t}', '{q}', '{policy}', '{ADMIN_A}', '{hash}', '{hash}', now(), 'AUTHORIZED', 0)"
        ))
        .await;
    }
    live.sql(&format!(
        "INSERT INTO orb_reservation (id, org_id, intent_id, gross, asset, expires_at, state) \
         VALUES (gen_random_uuid(), '{ORG_A}', '{}', 60, '{ASSET}', to_timestamp({}), 'HELD')",
        intent(1),
        NOW + 600
    ))
    .await;
    live.applied(
        "ACTIVATE_POLICY",
        json!({"kind": "ACTIVATE_POLICY", "policy_id": policy}),
        910,
        NOW,
    )
    .await;
    live.applied(
        "RESUME_TREASURY",
        json!({"kind": "RESUME_TREASURY"}),
        911,
        NOW,
    )
    .await;
    live.applied(
        "INTENT_PHASE",
        json!({"kind": "INTENT_PHASE", "intent_id": intent(1), "phase": "RESERVE", "digest": DIGEST}),
        912,
        NOW,
    )
    .await;

    let v = admin.get(&limits).await;
    assert_eq!(v.body["activePolicy"]["status"], "OBSERVED", "{}", v.body);
    assert_eq!(v.body["holds"]["complete"], false);
    assert_eq!(v.body["holds"]["items"][0]["amount"], "60");
    assert_eq!(v.body["holds"]["items"][0]["observation"]["ledger"], "912");
    assert_eq!(v.body["usage"][ASSET]["held"]["status"], "UNKNOWN");
    assert_eq!(
        v.body["usage"][ASSET]["utcDay"]["lastObserved"]["atLeast"],
        "60"
    );

    let ask = |n: u32| format!("{preflight}?intentId={}", intent(n));
    let over = admin.get(&ask(2)).await;
    assert_eq!(over.status, 200, "{}", over.body);
    assert_eq!(over.body["forecast"], true);
    assert_eq!(over.body["outcome"], "WOULD_REFUSE", "{}", over.body);
    assert_eq!(over.body["refusedBy"], json!(["DAILY"]));
    let edge = admin.get(&ask(3)).await;
    assert_eq!(edge.body["outcome"], "UNKNOWN", "{}", edge.body);
    assert_eq!(edge.body["refusedBy"], json!([]));
    let big = admin.get(&ask(4)).await;
    assert_eq!(big.body["refusedBy"], json!(["PER_INTENT", "DAILY"]));

    let other = Session::login(live.addr, ORG_B, &wallet(5)).await;
    assert_eq!(other.get(&limits).await.status, 404);
    assert_eq!(other.get(&ask(2)).await.status, 404);
    assert_eq!(
        admin
            .get(&format!("{preflight}?intentId={policy}"))
            .await
            .status,
        404
    );
    let auditor = Session::login(live.addr, ORG_A, &wallet(4)).await;
    assert_eq!(auditor.get(&ask(2)).await.status, 200);
    assert_eq!(
        auditor
            .post(&proposals, 40, json!({"action": "SET_ROLLING", "on": true}))
            .await
            .status,
        403
    );

    // A stale view refuses nothing and claims nothing.
    live.sql(&format!(
        "UPDATE orb_indexer_checkpoint SET updated_at = to_timestamp({})",
        NOW - 86_400
    ))
    .await;
    let stale = admin.get(&ask(4)).await;
    assert_eq!(stale.body["outcome"], "UNKNOWN", "{}", stale.body);
    assert_eq!(
        admin.get(&limits).await.body["holds"]["items"][0]["observation"]["status"],
        "UNKNOWN"
    );

    // GOV-18: the proposer cannot review; the other admin can. Hard bans are not a rule name.
    let exception = |rule: &str, digest: String| json!({"action": "APPROVE_EXCEPTION", "digest": digest, "rule": rule, "until": "2026-12-19T12:00:00Z"});
    let intent_digest = format!("0x{:064x}", 2);
    assert_eq!(
        admin
            .post(&proposals, 41, exception("WEEKLY", intent_digest.clone()))
            .await
            .status,
        403
    );
    let second = Session::login(live.addr, ORG_A, &wallet(2)).await;
    assert_eq!(
        second
            .post(&proposals, 42, exception("ASSET", intent_digest.clone()))
            .await
            .status,
        400
    );
    assert_eq!(
        second
            .post(&proposals, 43, exception("WEEKLY", DIGEST.to_owned()))
            .await
            .status,
        404
    );
    let ok = second
        .post(&proposals, 44, exception("WEEKLY", intent_digest))
        .await;
    assert_eq!(ok.status, 201, "{}", ok.body);
    assert_eq!(ok.body["function"], "approve_exception");

    let limits_body = json!({"action": "SET_LIMITS", "payeeCap": "100", "groups": [{"id": DIGEST, "aliases": [EVM]}],
        "riskAt": "0", "riskQuorum": 0, "weekly": "500", "monthly": "1000"});
    for (key, body, function, quorum) in [
        (50, limits_body, "set_limits", json!(6)),
        (
            51,
            json!({"action": "SET_POOL", "poolId": DIGEST, "cap": "40", "members": [wallet(3)]}),
            "set_pool",
            json!(9),
        ),
        (
            52,
            json!({"action": "SET_ROLLING", "on": false}),
            "set_rolling",
            json!(5),
        ),
        (
            53,
            json!({"action": "SET_ROLLING", "on": true}),
            "set_rolling",
            Value::Null,
        ),
        (
            54,
            json!({"action": "RELEASE_STALE", "digest": DIGEST}),
            "release_stale",
            Value::Null,
        ),
    ] {
        let r = admin.post(&proposals, key, body.clone()).await;
        assert_eq!(r.status, 201, "{body} {}", r.body);
        assert_eq!(r.body["function"], function);
        assert_eq!(r.body["quorum"]["configAction"], quorum);
        assert_eq!(
            admin.post(&proposals, key, body).await.body["id"],
            r.body["id"]
        );
    }
    let zero = json!({"action": "SET_POOL", "poolId": DIGEST, "cap": "0", "members": [wallet(3)]});
    assert_eq!(admin.post(&proposals, 55, zero).await.status, 422);
    assert_eq!(
        live.count("SELECT count(*) FROM orb_governance_proposal")
            .await,
        6
    );
}
