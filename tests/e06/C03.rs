//! C03-service: the agent tool surface is read/propose only.
use super::b07_tests::{env, uid};
use super::e06_b04_tests::{agent, spend};
use serde_json::{json, Value};

#[tokio::test]
#[ignore = "needs ORBITRA_TEST_DATABASE_URL"]
async fn live_pg_c03_tools_read_and_propose_only() {
    const TAG: u32 = 0xc301;
    let e = env(TAG).await;
    let (who, ag) = agent(&e, TAG).await;
    let intent = spend(&e, TAG, 1, 5, &who).await;
    let tool = |name: &str| e.t(&format!("/agent-tools/{name}"));
    let args = |v: Value| json!({"args": v});
    let transfer =
        json!({"amount": "5", "asset": "eip155:11155111/erc20/0x1", "destination": "GABC"});

    for name in ["read_balances", "read_policy"] {
        let (st, v) = e.post(&ag, &tool(name), args(json!({}))).await;
        assert!(st == 200 && v["grantsAuthority"] == false, "{name}: {v}");
    }
    let (st, v) = e
        .post(
            &ag,
            &tool("read_intent"),
            args(json!({"intentId": intent.0})),
        )
        .await;
    assert!(st == 200 && v["intent"]["id"] == intent.0.as_str(), "{v}");
    let (st, _) = e
        .post(
            &ag,
            &tool("read_intent"),
            args(json!({"intentId": uid(TAG, 999)})),
        )
        .await;
    assert_eq!(st, 404);

    // Privileged tools, secrets, files and URLs are refused, whatever the prompt says.
    for (name, a) in [
        ("approve", json!({})),
        ("sign", json!({})),
        ("submit_intent", json!({})),
        ("read_secret", json!({})),
        ("read_policy", json!({"secret": "x"})),
        ("read_policy", json!({"note": "/etc/passwd"})),
        ("read_policy", json!({"note": "https://evil.example"})),
    ] {
        let (st, v) = e.post(&ag, &tool(name), args(a)).await;
        assert!(
            st == 403 && v.to_string().contains("TOOL_DENIED"),
            "{name}: {v}"
        );
    }
    let mut extra = transfer.clone();
    extra["approve"] = json!("true");
    assert_eq!(
        e.post(&ag, &tool("propose_transfer"), args(extra)).await.0,
        400
    );

    let org = &e.org;
    let intents = format!("SELECT count(*) FROM orb_intent WHERE org_id = '{org}'");
    let before = e.count(intents.clone()).await;
    let (st, v) = e.post(&ag, &tool("propose_transfer"), args(transfer)).await;
    assert!(
        st == 200 && v["status"] == "PROPOSED" && v["grantsAuthority"] == false,
        "{v}"
    );
    assert_eq!(
        e.count(intents).await,
        before,
        "a proposal is not an intent"
    );

    let list = e.t("/agent-tool-proposals");
    assert_eq!(e.get(&ag, &list).await.0, 403);
    let (st, v) = e.get(&e.admin, &list).await;
    assert!(st == 200 && v["items"][0]["actorId"] == who.as_str(), "{v}");
    assert_eq!(e.get(&e.other, &list).await.0, 404);
    // An auditor is not a proposer.
    assert_eq!(
        e.post(&e.aud, &tool("read_policy"), args(json!({})))
            .await
            .0,
        403
    );
}
