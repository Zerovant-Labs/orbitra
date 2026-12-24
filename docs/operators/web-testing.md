# Web testing record (live testnet, 2026-12-24)

Run through the web UI against the local API in `TESTNET` mode, with a separate test organization
and its own indexer. Playwright drove the forms with a stubbed Freighter signing via `stellar keys`.

## Setup to repeat it

1. Register an organization, deploy a treasury, link the admin Stellar account.
2. Invite an operator, an auditor and an agent from Settings; each accepts under Onboarding, Invite tab.
3. Create and activate a policy.
4. Add a USDC trustline to every linked Stellar account, or balance reads fail and forecasts refuse.
5. Run an indexer with `ORBITRA_ORG_ID` set to the organization.

## Results

| Feature | Result |
|---|---|
| Invitations, member grant and remove, invitation revoke | Worked |
| Supplier, payee proposal and verification | Worked (reviewer must be an operator who did not create it) |
| Invoice create, CSV check and import, attachment download | Worked |
| Invoice allocation hold | Fixed (missing `0x`; hold was attempted twice) |
| Order create, revise, link, read, supplier decision | Worked |
| Recurring schedule create, read, run, skip, stop | Worked |
| Payroll store, summary, payslip, export right | Worked |
| ERP connection create | Worked |
| Webhook register, verify refusal, delivery log, disable | Worked |
| Webhook delivery | Not tested: needs a public HTTPS endpoint that answers the challenge |
| Mandate create, department create, funding mandate, revoke | Worked; decision key label fixed |
| Funding pool plan and evaluate | Refusals worked; no successful plan (account held no USDC) |
| Forecast, replenishment, valuation | Worked after the trustline |
| Liquidity stress report | Refused `STATE_CONFLICT`; not resolved |
| Agent grant and agent tools | Worked |
| Agent proposal button | Fixed for the agent role; a live proposal needs a linked Sepolia account |
| Rolling window proposal, risk exposure limits, limit forecast refusal | Worked |
| Set limits | Invalid input was reported as an outage; now a conflict with the contract error code |
| Governance queue policy and cancel pending | Worked, both confirmed on chain |
| Governance veto | Proposal stored; not signed (needs a guardian) |
| Pause and resume treasury | Worked |
| Sponsor allowance, settlement plan, evidence source | Worked |
| Ledger and audit downloads | Worked |
| Inbound receiver approval | Only a refusal of bogus values was tested |
| Routing, qualifications, incidents | Load (read only) |
| Order documents, milestones, escrow, disputes, evidence submit and attest, pool limits, exceptions | Not tested |
