#!/usr/bin/env python3
"""Self-check: every receipt fixture value is supported by the raw captures. Offline."""
import json, pathlib
here = pathlib.Path(__file__).parent
load = lambda p: json.loads((here / p).read_text())
word = lambda h, i: h[2:][64 * i:64 * (i + 1)]

for name in ("recovered-rejection", "applied"):
    r, raw = load(f"{name}.json"), f"raw/{name}/"
    b, a, src = r["binding"], r["amounts"], r["source"]
    tx = load(raw + "horizon-transaction.json")["response"]
    assert tx["successful"] and tx["ledger"] == src["ledger"] and tx["hash"] == src["txHash"]
    changes = load(raw + "horizon-operations.json")["response"]["_embedded"]["records"][0]["asset_balance_changes"]
    burn = [c for c in changes if c["type"] == "burn"]
    assert len(burn) == 1 and int(burn[0]["amount"].replace(".", "")) == int(src["amount"]) == int(a["gross"]) * 10
    msgs = load(raw + "iris-messages.json")["response"]["messages"]
    assert len(msgs) == 1 and msgs[0]["eventNonce"] == r["delivery"]["nonce"]
    assert msgs[0]["destinationMintTxHash"] == r["delivery"]["txHash"]
    d = msgs[0]["decodedMessage"]
    body = d["decodedMessageBody"]
    assert d["sourceDomain"] == "27" and d["destinationDomain"] == "0"
    assert d["destinationCaller"] == body["mintRecipient"] == b["vault"]
    assert body["amount"] == a["gross"] and body["feeExecuted"] == a["fee"]
    assert int(a["gross"]) - int(a["fee"]) == int(a["net"])
    assert body["hookData"].startswith("0x4f524231" + b["digest"][2:] + b["beneficiary"][2:] + b["target"][2:])

    state = load(raw + "state.json")
    topics, reads = state["topics"], state["response"]
    claim = reads["claims"]["result"]
    assert state["block"] == r["evidence"]["finalizedBlock"] and state["digest"] == b["digest"]
    assert int(word(claim, 2), 16) == int(a["net"])
    assert int(word(claim, 4), 16) == r["application"]["attempts"][-1]["attempt"]
    assert int(word(claim, 5), 16) == r["disposition"]["claimState"]
    assert int(reads["capacity"]["result"], 16) == int(b["depositCap"])
    assert int(word(reads["credits"]["result"], 1), 16) == int(a["deposited"])

    events = {}  # (txHash, name) -> (block, log)
    for f in (here / raw).glob("receipt-*.json"):
        rc = json.loads(f.read_text())["response"]
        assert rc["status"] == "0x1"
        for log in rc["logs"]:
            for n, t in topics.items():
                if n != "Transfer" and log["topics"][0] == t and log["topics"][1] == b["digest"]:
                    assert log["address"] in (b["vault"], b["target"]) and not log.get("removed")
                    events[(rc["transactionHash"], n)] = (int(rc["blockNumber"], 16), log)
    assert (r["delivery"]["txHash"], "Funded") in events
    for at in r["application"]["attempts"]:
        block, log = events[(at["txHash"], "Rejected" if at["outcome"] == "REJECTED" else "Applied")]
        assert (block, int(log["logIndex"], 16)) == (at["block"], at["logIndex"])
        assert int(word(log["data"], 0), 16) == at["attempt"]
        if at["outcome"] == "REJECTED":
            assert int(word(log["data"], 1), 16) == at["reasonCode"]
    if int(a["reclaimed"]):
        _, log = events[(r["disposition"]["txHash"], "Reclaimed")]
        assert int(log["data"], 16) == int(a["reclaimed"])
        assert log["topics"][2][-40:] == r["disposition"]["address"][2:]
    print("ok", name)
