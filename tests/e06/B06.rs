//! B06 service: SET-02..06, 10, 11, 13, 14 and REL-06 through the service. Harness shared with `B01.rs`.

use super::*;
use crate::b01::tests::{wallet, Live, Session, ORG_A};
use serde_json::json;

const NET: &str = "stellar:testnet";

fn leg(n: u8, fixed: Option<&str>, bps: Option<u32>) -> Value {
    json!({"recipient": wallet(n), "network": NET, "fixed": fixed, "bps": bps})
}

fn plan(net: &str, sponsor: &str, legs: Vec<Value>) -> Value {
    json!({"asset": "USDC", "network": NET, "net": net, "feeCap": "1", "sponsorAtoms": sponsor,
        "legs": legs})
}

fn three() -> Vec<Value> {
    vec![
        leg(11, Some("5994"), None),
        leg(12, Some("2997"), None),
        leg(13, Some("999"), None),
    ]
}

fn digest(v: &Value) -> String {
    v["digest"].as_str().expect("digest").to_owned()
}

#[test]
fn set_04_05_allocation_ids_and_bad_input() {
    let input = |v: Value| serde_json::from_value::<PlanInput>(v).expect("plan");
    let run = |v: Value, treasury: &str| build(&input(v), treasury, 0, "x");
    let ok = || {
        plan(
            "101",
            "0",
            vec![
                leg(11, Some("11"), None),
                leg(12, None, Some(6000)),
                leg(13, None, Some(4000)),
            ],
        )
    };
    let (legs, d) = run(ok(), "t").expect("build");
    let amounts: Vec<&str> = legs.iter().map(|l| l.amount.as_str()).collect();
    assert_eq!(amounts, ["11", "54", "36"]);
    assert_ne!(legs[0].leg_id, legs[1].leg_id);
    assert_eq!(run(ok(), "t").expect("replay").1, d);
    assert_ne!(run(ok(), "other").expect("treasury").1, d);
    let bad = |v: Value| run(v, "t").err().expect("refused").body.message;
    let five = |n: u8| (0..n).map(|i| leg(20 + i, None, Some(2000))).collect();
    let split = run(plan("101", "0", five(5)), "t").expect("five");
    assert_eq!(split.0.len(), 5);
    assert_eq!(bad(plan("101", "0", vec![])), "LegCount(0)");
    assert_eq!(bad(plan("101", "0", five(6))), "LegCount(6)");
    let twice = vec![leg(11, Some("1"), None), leg(11, Some("100"), None)];
    assert_eq!(bad(plan("101", "0", twice)), "DuplicateDestination");
    let mut other = leg(11, Some("101"), None);
    other["network"] = json!("eip155:11155111");
    other["recipient"] = json!("0x1111111111111111111111111111111111111111");
    assert!(bad(plan("101", "0", vec![other])).starts_with("WrongNetwork"));
    let short = vec![leg(11, None, Some(9999))];
    assert_eq!(bad(plan("101", "0", short)), "BpsSum(9999)");
    let over = vec![leg(11, Some("102"), None)];
    assert_eq!(bad(plan("101", "0", over)), "FixedExceedsNet");
}

#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b06_segregated_legs() {
    let live = Live::start("orbitra_b06").await;
    let admin = &live.admin;
    let second = Session::login(live.addr, ORG_A, &wallet(2)).await;
    let mut backend = crate::treasury::BackendState::local_default();
    backend.connect_pg(&live.url).await.expect("pg");
    let plans = live.path("settlement-plans");
    let allowance = live.path("sponsor-allowance");
    let adapters = live.path("settlement-adapters");

    // SET-10: the sponsor allowance is reserved once.
    let put = admin
        .send("PUT", &allowance, 20, json!({"allowance": "10"}))
        .await;
    assert_eq!(put.status, 200, "{}", put.body);
    let made = admin.post(&plans, 21, plan("9990", "8", three())).await;
    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.body["grantsAuthority"], false);
    let again = admin.post(&plans, 21, plan("9990", "8", three())).await;
    assert_eq!(again.body["id"], made.body["id"]);
    let dry = admin.post(&plans, 22, plan("9990", "8", three())).await;
    assert_eq!(dry.body["message"], "SponsorExhausted", "{}", dry.body);
    let id = made.body["id"].as_str().expect("id").to_owned();
    let at = |tail: &str| format!("{plans}/{id}/{tail}");
    let d0 = digest(&made.body);

    // SET-02: no self-approval, and one more sponsor atom kills the approval.
    let own = admin
        .post(&at("approvals"), 23, json!({"digest": d0}))
        .await;
    assert_eq!(own.body["message"], "SelfApproval", "{}", own.body);
    let ok = second
        .post(&at("approvals"), 24, json!({"digest": d0}))
        .await;
    assert_eq!(ok.body["approvals"].as_array().map(Vec::len), Some(1));
    let amend = json!({"digest": d0, "plan": plan("9990", "9", three())});
    let edited = admin.post(&at("amend"), 25, amend).await;
    assert_eq!(edited.status, 200, "{}", edited.body);
    assert_eq!(edited.body["approvals"], json!([]));
    let d1 = digest(&edited.body);
    assert_ne!(d0, d1);
    let stale = second
        .post(&at("approvals"), 26, json!({"digest": d0}))
        .await;
    assert_eq!(stale.body["message"], "ApprovalDigestMismatch");
    // Editing back to the old terms is still a new digest with no approvals.
    let back = json!({"digest": d1, "plan": plan("9990", "8", three())});
    let reverted = admin.post(&at("amend"), 45, back).await;
    assert_ne!(digest(&reverted.body), d0, "{}", reverted.body);
    assert_eq!(reverted.body["approvals"], json!([]));
    let d1 = digest(&reverted.body);

    // SET-10: self-pay drops the approval and frees the reservation once.
    let selfpay = admin.post(&at("self-pay"), 27, json!({"digest": d1})).await;
    assert_eq!(selfpay.body["sponsorAtoms"], "0", "{}", selfpay.body);
    let d2 = digest(&selfpay.body);
    let twice = admin.post(&at("self-pay"), 28, json!({"digest": d2})).await;
    assert_eq!(twice.body["message"], "NotSponsored");
    let freed = admin.post(&plans, 29, plan("9990", "10", three())).await;
    assert_eq!(freed.status, 201, "{}", freed.body);

    // SET-11: only the registered identity may be locked.
    let adapter = json!({"address": "adapter-1", "codeHash": hex_prefixed(&[7; 32]),
        "version": 1, "operation": "TRANSFER"});
    let lock = |adapter: &Value| json!({"digest": d2, "adapter": adapter});
    let set = |registered: bool| json!({"adapter": adapter, "registered": registered});
    let dispatch = at("dispatch-lock");
    let unapproved = admin.post(&dispatch, 30, lock(&adapter)).await;
    assert_eq!(unapproved.body["message"], "NotApproved");
    let approved = second
        .post(&at("approvals"), 31, json!({"digest": d2}))
        .await;
    assert_eq!(approved.status, 200, "{}", approved.body);
    admin.send("PUT", &adapters, 32, set(true)).await;
    let mut upgraded = adapter.clone();
    upgraded["version"] = json!(2);
    let wrong = admin.post(&dispatch, 33, lock(&upgraded)).await;
    assert_eq!(wrong.body["message"], "AdapterMismatch");
    admin.send("PUT", &adapters, 34, set(false)).await;
    let gone = admin.post(&dispatch, 35, lock(&adapter)).await;
    assert_eq!(gone.body["message"], "AdapterNotRegistered");
    let see = |position: usize, result: LegResult| {
        let (backend, treasury, id) = (backend.clone(), live.treasury.clone(), id.clone());
        async move {
            observe_leg(&backend, ORG_A, &treasury, &id, position, result, "t")
                .await
                .map_err(|e| e.body.message)
        }
    };
    let early = see(0, LegResult::Applied).await;
    assert_eq!(early, Err("NotDispatched".to_owned()));
    admin.send("PUT", &adapters, 36, set(true)).await;
    let locked = admin.post(&dispatch, 37, lock(&adapter)).await;
    assert_eq!(locked.body["dispatch"], "LOCKED", "{}", locked.body);
    // Unregistering afterwards leaves the locked plan and its claims alone.
    admin.send("PUT", &adapters, 38, set(false)).await;

    // SET-14: nothing is amended once a dispatch may have happened.
    let amend = json!({"digest": d2, "plan": plan("9990", "0", three())});
    let late = admin.post(&at("amend"), 39, amend).await;
    assert_eq!(late.body["message"], "AmendAfterDispatch");

    // SET-06: A and B apply, C is rejected, and one of retry or reclaim wins.
    assert_eq!(see(0, LegResult::Applied).await, Ok(None));
    assert_eq!(see(1, LegResult::Applied).await, Ok(None));
    let c_result = see(2, LegResult::Rejected).await;
    assert_eq!(c_result, Ok(Some("REJECTED".to_owned())));
    let resolution = |action: &str| json!({"digest": d2, "action": action});
    let c = at("legs/2/resolution");
    let (retry, reclaim) = tokio::join!(
        admin.post(&c, 40, resolution("RETRY")),
        second.post(&c, 41, resolution("RECLAIM"))
    );
    let mut statuses = [retry.status, reclaim.status];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 409], "{} {}", retry.body, reclaim.body);
    let closed = admin
        .post(&at("legs/0/resolution"), 42, resolution("RECLAIM"))
        .await;
    assert_eq!(closed.body["message"], "ClosedLeg");
    let flipped = see(0, LegResult::Rejected).await;
    assert_eq!(flipped, Err("ClosedLeg".to_owned()));
}

/// SET-13: a bad action outcome rejects the leg and keeps the claim.
#[tokio::test]
#[ignore = "requires ORBITRA_TEST_DATABASE_URL pointing to PostgreSQL 17"]
async fn live_pg_b06_action_outcome() {
    let live = Live::start("orbitra_b06_action").await;
    let second = Session::login(live.addr, ORG_A, &wallet(2)).await;
    let mut backend = crate::treasury::BackendState::local_default();
    backend.connect_pg(&live.url).await.expect("pg");
    let mut deposit = leg(11, Some("100"), None);
    deposit["minShares"] = json!("100");
    let plans = live.path("settlement-plans");
    let made = live
        .admin
        .post(&plans, 50, plan("100", "0", vec![deposit]))
        .await;
    assert_eq!(made.status, 201, "{}", made.body);
    let id = made.body["id"].as_str().expect("id").to_owned();
    let d = digest(&made.body);
    let adapter = json!({"address": "a", "codeHash": hex_prefixed(&[7; 32]), "version": 1,
        "operation": "DEPOSIT"});
    let set = json!({"adapter": adapter, "registered": true});
    live.admin
        .send("PUT", &live.path("settlement-adapters"), 51, set)
        .await;
    second
        .post(&format!("{plans}/{id}/approvals"), 52, json!({"digest": d}))
        .await;
    let lock = json!({"digest": d, "adapter": adapter});
    let locked = live
        .admin
        .post(&format!("{plans}/{id}/dispatch-lock"), 53, lock)
        .await;
    assert_eq!(locked.status, 200, "{}", locked.body);
    let see = |result: LegResult| {
        let (backend, treasury, id) = (backend.clone(), live.treasury.clone(), id.clone());
        async move {
            observe_leg(&backend, ORG_A, &treasury, &id, 0, result, "t")
                .await
                .map_err(|e| e.body.message)
        }
    };
    let bare = see(LegResult::Applied).await;
    assert_eq!(bare, Err("ActionOutcomeRequired".to_owned()));
    let short = ActionObservation {
        observed_shares: 99,
        owner: wallet(11),
        pulled: 100,
        residual_allowance: 0,
    };
    let reason = see(LegResult::Action(short)).await.expect("observe");
    assert!(reason.is_some_and(|r| r.starts_with("ShortOutput")));
    let read = live.admin.get(&format!("{plans}/{id}")).await;
    assert_eq!(read.body["legs"][0]["state"], "REJECTED");
    assert_eq!(read.body["legs"][0]["amount"], "100");
}

// Same vector as apps/web/test/split-vector.test.mjs.
#[test]
fn split_5_4_shared_vector() {
    let v: serde_json::Value =
        serde_json::from_str(include_str!("../../spec/fixtures/split-5_4.json")).unwrap();
    let atoms = |x: &serde_json::Value| x.as_str().unwrap().parse::<u128>().unwrap();
    let legs: Vec<orbitra_settlement::ledger::Leg> = v["legs"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(i, l)| orbitra_settlement::ledger::Leg {
            recipient: format!("0x{:040x}", i + 1),
            network: "eip155:11155111".to_owned(),
            amount: orbitra_settlement::ledger::LegAmount::Bps(l["bps"].as_u64().unwrap() as u32),
        })
        .collect();
    let want: Vec<u128> = v["legs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| atoms(&l["amount"]))
        .collect();
    assert_eq!(
        orbitra_settlement::ledger::allocate_legs(atoms(&v["net"]), &legs).unwrap(),
        want
    );
}
