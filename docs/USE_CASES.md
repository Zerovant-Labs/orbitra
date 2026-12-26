# Use Cases

Each workflow below states the problem, the Tallyrail flow, the controls that apply, the expected outcome, and what is actually implemented today. Workflows marked ILLUSTRATIVE describe how a team could use the product; they are not demonstrated customer deployments. All execution today is on Stellar Testnet and Ethereum Sepolia with test assets.

Common boundary: policy-controlled outbound settlement is Stellar to Sepolia. Inbound CCTP funding (Sepolia to Stellar) is assisted funding signed by an EOA and is not policy-controlled. There is no Tallyrail CLI. Agents propose; humans authorize dispatch. See [LIMITATIONS](LIMITATIONS.md).

## Target users and validation status

The initial product audience is the finance operator or treasury administrator moving liquidity between chains. Their job is to move an approved amount to an approved destination, prove the business outcome and handle eligible exceptions without granting an agent unrestricted spending authority.

| What we can substantiate | What remains to validate |
| :--- | :--- |
| Operator-run testnet settlement, destination recovery and token transfers; see [L02-L07](../evidence/lead/live/) and [demo guide](DEMO.md). | Independent treasury users completing the workflow in their own browser wallets. |
| Documented policy limits, approval binding and negative enforcement checks. | Whether operators find policy setup and reconciliation easy enough for routine use. |
| Reference deposit integration and deterministic agent proposals. | Demand for specific external applications and real-world treasury integrations. |

The repository evidence shows technical testnet execution, not independently documented customer feedback, production usage, or adoption metrics. Illustrative scenarios below are target workflows, not named customer deployments.

For future validation, invite treasury operators or Stellar developers to inspect a successful settlement and a recoverable failure, explain gross versus net amounts, and attempt policy configuration with test assets. Record the date, environment, anonymized role, task result and friction points with participant permission. Do not count fixture replay, operator transactions or wallet addresses as independent users.

## 1. Cross-chain treasury rebalancing

- Problem: balances drift between chains; operators move funds by hand and cannot prove the destination purpose was met.
- Workflow: observe balances, create an intent (route, amount, beneficiary, action), policy evaluation, threshold approvals on the exact digest, reserve, dispatch, track delivery, reconcile.
- Controls: asset, route, beneficiary and action allowlists; per-intent, daily and cumulative caps; fee cap; minimum receipt. See [TREASURY_POLICIES](TREASURY_POLICIES.md).
- Outcome: `COMPLETED` only after destination evidence (for CCTP with `REFERENCE_DEPOSIT`: vault `Applied` and deposit credited).
- Boundary: demonstrated live for CCTP USDC (L03). OFT and ITS routes move test tokens ORBLZ and ORBAX only.

## 2. Business and supplier payments (ILLUSTRATIVE)

- Problem: paying a supplier on another chain needs an allowlisted recipient and a record of what arrived net of fees.
- Workflow: allowlist the supplier address as a beneficiary, create an intent with `TRANSFER`, approve, dispatch, read the receipt.
- Controls: beneficiary allowlist, per-intent cap, minimum receipt, absolute fee cap.
- Outcome: receipt records actual received amount and fees.
- Boundary: testnet only. No invoicing, accounting export integrations, or fiat rails.

## 3. DAO treasury governance (ILLUSTRATIVE)

- Problem: spending authority is vague and signers can approve different things than what executes.
- Workflow: admins activate a policy with an approval threshold over a set of approver admins; each approver approves the same digest on-chain; operator reserves and dispatches.
- Controls: threshold of distinct approvers (the proposer cannot approve its own intent), policy versioning, revoke, pause.
- Outcome: no dispatch without threshold approvals that match the digest.
- Boundary: approvers must be contract admins (max 8). No token-voting or proposal-forum integration.

## 4. Fintech liquidity management (ILLUSTRATIVE)

- Problem: liquidity must be topped up on a destination chain within budget, with clear failure handling.
- Workflow: daily cap and cumulative ceiling bound outflow; intents with `REFERENCE_DEPOSIT` fund a destination application; failure leaves funds in a claim.
- Controls: daily cap (UTC day), exposure ceiling, fee caps.
- Outcome: either applied, or recoverable and reclaimable by the beneficiary. See [RECOVERY](RECOVERY.md).
- Boundary: the destination action is a reference deposit contract, not a customer integration.

## 5. DeFi protocol treasury operations (ILLUSTRATIVE)

- Problem: protocol treasuries want to seed destination contracts but must limit blast radius.
- Workflow: policy limits routes and actions; intents bind the handler address; vault verifies the hook and amounts before crediting.
- Controls: action allowlist, handler binding in the intent digest, replay protection by nonce and digest.
- Outcome: duplicate or spoofed deliveries revert (L1 adversarial proofs in the README).
- Boundary: only `TRANSFER` and `REFERENCE_DEPOSIT` actions exist.

## 6. Bounded AI-agent financial operations

- Problem: agents should not hold spending authority.
- Workflow: an admin creates an on-chain grant (agent, one route, one asset, per-proposal cap, expiry). The planner computes a deficit and proposes an intent. Humans approve; an operator dispatches.
- Controls: grant cap, route and asset match, expiry, revocation, human threshold approvals. See [AGENT_DELEGATION](AGENT_DELEGATION.md).
- Outcome: proposals with explained fee and amount; no agent-initiated spend.
- Boundary: the planner is deterministic code in `crates/agent`; no autonomous scheduler spends funds. Proposal flow is covered by tests, not by a live transaction.

## 7. Embedded settlement via API and SDK

- Problem: applications want settlement status and recovery without building bridge plumbing.
- Workflow: use the REST API (`/api/v1`) through `@orbitra/sdk` (TypeScript) or `orbitra-sdk` (Rust): quote, create intent, evaluate, approve, prepare, submit, poll timeline, read receipt.
- Controls: session auth, CSRF, idempotency, tenant isolation.
- Outcome: typed access to the full intent lifecycle. See [INTEGRATION](INTEGRATION.md).
- Boundary: `@orbitra/sdk` is private and unpublished; clients are in the monorepo. Signing is done by the user's wallet, not by the SDK.
