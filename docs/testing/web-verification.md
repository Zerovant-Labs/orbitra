# Web verification record

What was exercised through the web app on Stellar Testnet and Ethereum Sepolia, what happened, and how to run it again. Read this before retesting anything.

- Dates: 2026-12-23 to 2026-12-24, with dated sections for 2026-12-25 and 2026-12-26 below. The first runs were on branch `ui/revamp`; most of it is on `main` through PR 45. The reclaim fixes (`613e756`) were not merged or deployed when written.
- Wallets: a scripted browser with a stub wallet signing by CLI keys. **No real browser extension was used.**
- Test tokens only. Nothing here is mainnet or audit evidence, and it is not release evidence. The CCTP transfer and reclaim hashes are listed in `evidence/e01/testnet/cctp-web.md`, so `/verify` finds them.

## Status by feature

| Feature | Status | Notes |
|---|---|---|
| Organization register, treasury deploy, Stellar and Sepolia account link, member invite and accept | Worked after fixes | |
| Treasury member add and remove | Worked | A treasury `AUDITOR` grant overrides an `OPERATOR` role: quote returns 403 |
| Policy create, activate (tighten) | Worked | Direct loosening is refused (409) |
| Policy queue (loosen), pause, resume, revoke | Worked after `32961fc` | Loosening waits 86400 s |
| Governance proposal signing, admin rotation, quorum changes | Fixed `ac5d110`, `ba0e3cc` | |
| Agent grant and revoke | Fixed `d7f1262`, `166253d` | |
| Multi-party approval, threshold 2 | Worked | One approval keeps `AWAITING APPROVAL` |
| Quote, intent, policy check, approve, reserve | Worked after fixes | |
| Cancel and release on-chain hold | Fixed `32b39df` | One `VOID` prepare returned 503, likely a transient RPC timeout; not retried |
| CCTP rail setup and funding from Treasuries page | Built `3e53899`, never clicked with a real signature | Copies the default vault, so dispatch now refuses those rails. Use `wire-cctp-rail.sh` |
| Stellar → Sepolia: dispatch, mint, deposit, `COMPLETED` | **Worked end to end** | Intent `7f4d62b8` below |
| `/verify` | Worked | |
| Suppliers, invoices, schedules, departments, settlements, sponsor, ERP, evidence, auditor, ledger, reports screens | Worked after fixes | |
| Recovery and reclaim after a rejected deposit | **Reclaim worked** | Intent `496b986f` is `RECLAIMED`, reclaim `0x2dc8dca36b22a668eeb139bfb44d0335772a4f22f4d826977143ae13ad835785`. Retry ran once later (`9981df96` below) |
| Sepolia → Stellar, `COMPLETED` | Worked (fix `f476678`) | Intent `4399e07c` below needed a mint sent outside the app and a reset in a database copy. Later intent `b6ddb1f8` needed neither |
| Invitations, invitation revoke, supplier, payee proposal and verification | Worked | The payee reviewer must be an operator who did not create it |
| Invoice create, CSV check and import, attachment download | Worked | |
| Invoice allocation hold, cancel | Fixed (hold); cancel worked | Hold was missing `0x` |
| Order create, revise, link, read, supplier decision | Worked | |
| Order invoice and delivery documents, three-way match | Worked | The order creator cannot sign the delivery (403). A mismatch blocks payment |
| Milestones, evidence sources, signed verdicts | Worked | Two verdicts move a threshold-2 milestone to `SATISFIED` |
| Disputes open and resolve | Worked | The opener cannot resolve |
| Evidence submit, attest, review, rule, grant, disclose, revoke | Worked; a duplicate field id on Review action fixed | The submitter cannot clear a review. An auditor is refused without a live grant |
| Recurring schedules, payroll, ERP connect | Worked | |
| Webhook register, verify refusal, delivery log, disable | Worked | Needs `ORBITRA_WEBHOOK_SECRET_KEY` |
| Webhook delivery | Not tested | Needs a public HTTPS endpoint |
| Mandates, departments, funding mandates, forecast, replenishment, valuation | Worked | Forecast needs a USDC trustline on every linked account |
| Funding pool plan and evaluate | Worked | Evaluate returns `PENDING` before the threshold |
| Liquidity stress report | Worked | An earlier `STATE_CONFLICT` is what a stale balance observation returns: run the indexer |
| Set limits, department pool, rolling window, risk limits | Worked (limit changes stay unsigned proposals) | Pool id is 32-byte hex; help text added |
| Limit exception | Refusal only | A random digest returns `NOT_FOUND`; no over-limit intent was prepared |
| Governance queue, veto, cancel pending | **Worked on chain** | Veto is signed by an admin. No guardian is needed |
| Sponsor allowance, settlement plan, ledger and audit downloads | Worked | |
| Inbound receiver approval | Worked | Stored with random test hashes; no burn was matched to it |
| Agent grant and tools | Worked | A live agent proposal needs a linked Sepolia account |
| Routing, qualifications, incidents | Load | Read only |
| Escrow | No separate control | Holds are covered by allocation and dispute rows |
| LayerZero ORBLZ and Axelar ORBAX transfers | Worked later (2026-12-25 and 2026-12-26) | Blocked on 2026-12-24; then completed on new rails, see [the run](#layerzero-and-axelar-in-the-web-app-2026-12-25-and-2026-12-26-utc) |
| Intent V2 (`approve_v2`, `reserve_v2`, `dispatch_v2`) | **Not built** | Contract exports them; API and web call only v1. Do not claim V2 |
| Upgrade and rail governance actions from web | Not tested | |
| Testnet manifest update, release evidence, live site deploy | Manifest updated and web record signed; site deploy not done | See Signed record |

## Automated suite (base `10b46a2`, fixes in `f5d230b`)

| Check | Result |
|---|---|
| Typecheck, web build, `cargo fmt --check`, `clippy -D warnings` | pass |
| Web tests | 34/34 and 122/122 |
| Browser e2e | 141 passed, 0 failed, 10 deferred; accessibility rules did not run (no `axe-core`) |
| `cargo test` | api 193, indexer 28, other crates 111; 0 failed |
| Ignored Postgres tests | indexer 27/27; api 60/61, the 61st passes alone |

Later commits (`65cea56`, `a20a725`) were not covered by this run. Known test flakes: `live_pg_hydrate_loads_only_newest_balance_observation` compares a global row count; on an empty cluster the first Postgres run can fail on a role-creation race. Source `.orbitra/activate.sh` from the repo root, or `UI-01` fails.

## Evidence

### Stellar → Sepolia, completed: intent `7f4d62b8-b39b-4440-9d69-c1f32894a653`

| Step | Transaction |
|---|---|
| Dispatch (Stellar burn, 1 USDC) | `d468fe5fa5da2a665350b41d75d605b0fa50fa6f6c743e426c5d81300b17e4a9` |
| Mint (Sepolia) | `0x6f7d6fe3ba93450a5a9baba6510590d4a8ff96d3fad10cacfe35554aa028bf5f` |
| Deposit (Sepolia) | `0xb2224a8b49e40e1d4f5cde13a4314e29058ddfbd2a630ab1431fa2540fa9b951` |

Treasury contract `CAK6JCTVEZZBEZTURGTC5UCTUUCXWRL456MUB7P3RWP4C5PCCAW6F2CT`, rail `CCPPW5NPAPEZWR6QHL53K5YYUYANU4INLQA2EQXULPLWYN2T7R7ZHXIS`, OrbitraVault `0x6d2f3Df176f810D52Da3771F5C391616e79e3bCe` (deploy `0x7fbfc179cb5f3efb6ad5598a6654eacc523406f6bdddbb0248824e7edc5b66cd`), ReferenceDeposit `0xA15a818c7DB36609D94090B682654e8878F786F5` (deploy `0x7fbd03e86e9dcf2c76d1824fc6e3b93ebe8d7b6e71c86997b41d441bcb56345b`, capacity 1 USDC).

Left over: intent `e938a5af` is `RECONCILIATION_REQUIRED` (indexer had a stale vault address). Its burn `7adaee898d6fda71e65cc070c600f5d1866d4e5d8460d1f4b4e8e0ffd3ca99e6` is unminted and the web offers no way out of that state.

### Stellar → Sepolia, completed: intent `af31e06c-6f37-4693-a9fa-9a22a573d4e0`

| Step | Transaction |
|---|---|
| Mint (Sepolia) | `0x3d2fe203a47121727ad5f83c53b43618e2fa1bb91665e8e8277be9003523f005` |
| Deposit (Sepolia) | `0xf2ee0c9521e70d2096bab1fd05bc8b1655725b83c26724d899bdfa58af969ba2` |

`/verify` shows these and the two `7f4d62b8` hashes as succeeded on chain.

### Sepolia → Stellar, completed: intent `4399e07c-bb86-419f-bd39-ac3eab47a2e2`

1 USDC to treasury `CBXO66XXBMKHJVGAI7SEUWIYXIL5QHTAEWLNJUMGVXRGKOQ4URIYFDS4`.

| Step | Transaction |
|---|---|
| Approvals (Sepolia) | `0x3171635d38ea9dfebcd1dd11f094186dedf05e6b02584b7a4f3fcd9965894307`, `0x08163eb16e1d277df6a943c68b407f33d2888cc439fa0713a1e3f8515b2a1059` |
| Burn (Sepolia) | `0x7cb90a4cf90ea7bc2d858db19fc7f383c5977ecc328a67189122fbe0cf07accf` |
| `mint_and_forward` (Stellar, CLI) | `096402b39742faab580e89cfe8dcb93096ffbfd805b2ae2cbe67c111081e4670` |

All four confirmed successful on the public RPC and Horizon. A 120 s quote leaves little time to sign.

### Governance veto

Treasury `CAIJQGOYKSGASSCCJC5ZMLCI5UCEQTBF4ZOJGCBGBMTB2J326TW4PSEY`, test organization `009eddc0`.

| Step | Transaction |
|---|---|
| Queue policy | `6b2a1ac53e3a75739b38bdd49e83c5734440772b7b7aa0a6dc14770144484d9b` |
| Veto pending | `aa4ac231dd6a0895b48494741935db4244751215d3d058581024786598984ad3` |
| Cancel pending | `3590b71aca918da92ced8c098af00b7d85caddde751ef6a29b395214fa2c2239` |

### Multi-party approval: intent `ff56181f-5ca7-478c-b23e-038a0620aaff`

Contract `CBBORDXJKUWJT4JVEUZMDHDYKW6GNE7II2GZHYUYP3FDFRNYFJSEPQO5`.

| Step | Transaction |
|---|---|
| Activate policy | `0xc6836330f851438fb4081c527fc917b1a6e79727ed1dda8456c3afe3d05800e4` |
| Approval 1 | `0xfe0d708e1e398112def4308b7b6321ffbe3eab0165b3d325a9a13872a0fa7d18` |
| Approval 2 | `0xdc8c8efa82d1ea902e810c123427f976c1dc67607c73fd11d0081bd4d4486a2d` |
| Reserve | `0xf99ad05ebdeafffe8bf130ce3b645084ac050ffdfd37dbc750cf4ac8acb4ded9` |

Hashes are copied from page text; some may be truncated. Confirm on the explorer before quoting them.

### Sepolia → Stellar, partial: intent `07146290-8227-47d5-a8b7-fe3554390a0e`

Treasury `CBXO66XXBMKHJVGAI7SEUWIYXIL5QHTAEWLNJUMGVXRGKOQ4URIYFDS4`.

| Step | Via | Transaction |
|---|---|---|
| `approve_funding` | web | `0xca1ce11988e0657969e08a0beac6a8d705479f0fe476675aaa88a99b5c203ce6` |
| USDC `approve` (Sepolia) | web | `0xc2a173d4bd62643f0fc10f3a3245ecb4f4d9dfb03323b7e579db6c885c3d68f2` |
| `depositForBurnWithHook` | web | `0x51fe729f9b6aece978091ed113032ec41750948dc99ef6796c78ea135376601b` |
| `mint_and_forward`, 2 USDC | **CLI** | `309279d378a2616c1ec0b9fa22036d0dc55564a940c83a2294009b13eef5c228` |

A CLI-only round trip with other contracts is in `evidence/e01/testnet/cctp-live.md`.

## Rerun

### Live stack

All state lives in `.orbitra/work/live/` (ignored by git): `env.sh`, `manifest.json`, `bin/`, Postgres data, certificates.

| Service | Address | Start |
|---|---|---|
| Postgres 17 | `127.0.0.1:55433`, database `orbitra_live` | `pg_ctl` |
| API | `127.0.0.1:8082` | `source ./env.sh && ./bin/orbitra-api` |
| Web | `:3000` | `source ./env.sh`, then in `apps/web`: `pnpm build && PORT=3000 pnpm start` |
| TLS front | `https://orbitra.127.0.0.1.nip.io:3443` | `node scripts/testnet/web-drive/front.mjs` in the cert directory |
| Indexer | none | `source ./env.sh && ORBITRA_ORG_ID=<org> ./bin/orbitra-indexer daemon --poll-secs 10` |

Start in that order. Health: `GET /healthz` and `/readyz` on the API.

Variables in `env.sh`: `ORBITRA_MODE`, `ORBITRA_ORIGIN`, `ORBITRA_SLOT`, `ORBITRA_MANIFEST`, `ORBITRA_AUTH_SIGNING_KEY`, `DATABASE_URL`, `ORBITRA_DATABASE_URL`, `ORBITRA_SOROBAN_RPC_URL`, `ORBITRA_SEPOLIA_RPC_URL`, `ORBITRA_IRIS_URL`, `ORBITRA_VAULT_EVM`, `ORBITRA_REFERENCE_DEPOSIT_EVM`, `ORBITRA_VAULT_ADDRESS`, `ORBITRA_R3_POLICY_WASM_HASH`, `ORBITRA_R3_DEFAULT_RAILS`, `NEXT_PUBLIC_ORBITRA_VAULT_ADDRESS`, `ORBITRA_WEBHOOK_SECRET_KEY` (32-byte hex).

- Changed code or addresses: rebuild, then restart **API, web and indexer together**. A service left on old addresses quarantines transfers.
- `NEXT_PUBLIC_*` is baked in at web build time.
- Never copy a new binary over a running one (macOS kills it, exit 137). `rm` the file, then `cp`.
- A shared `CARGO_TARGET_DIR` can leave stale binaries: `find crates -name '*.rs' -exec touch {} +` before building.
- The indexer follows one organization.
- A new test organization needs: register, deploy a treasury, link the admin account, invite operator, auditor and agent (each accepts under Onboarding, Invite), activate a policy, add a USDC trustline to every linked Stellar account, run an indexer for it.
- Rebuilding `apps/web` while `next start` is running breaks the running site (chunks return 500). Restart it after every build.

### A transfer

See [`scripts/testnet/web-drive`](../../scripts/testnet/web-drive/README.md). A new treasury needs its own Sepolia vault pair and CCTP rail (`scripts/testnet/wire-cctp-rail.sh`, used for the Recovery Drill Treasury below) plus testnet USDC in the treasury contract.

## Gotchas

| Symptom | Cause |
|---|---|
| Contract `#1 Auth` on approve | Self-approval. The approver must differ from the proposer |
| Contract `#7 Budget` on reserve | Cancelled or abandoned intents still hold the daily cap. Release the holds |
| Contract `#10 Recipient` on dispatch | Rail names another vault or deposit |
| Contract `#13 State` on activate | Loosening needs `queue_policy` and the delay. On dispatch: rail config has another treasury's epoch |
| Contract `#14 Provider` on dispatch | Read the inner error: wrong rail, no USDC in the treasury, wrong handler or epoch |
| `STALE_QUOTE` | Quote lives 120 s; intent, approval, reserve and dispatch prepare must fit |
| Mint succeeds, vault never accepts | `OrbitraVault.sourceTreasury` is immutable: one vault and one ReferenceDeposit per treasury |
| Deposit rejected | ReferenceDeposit capacity is used up |
| `RECEIVED` or `COMPLETED` shows late | Observe jobs back off; waiting on Sepolia finality takes about 13 to 19 minutes. To retry now: `update orb_outbox_job set due_at=now() where subject_id='<intent>'` |
| Stuck `RECEIVED`, `eth_getLogs: error sending request` | Mint stored with block height 0, scan started at genesis. Fixed `a20a725` |
| Mixed-case EVM address ignored or rejected | Fixed for web, API env and vault; keep API input lowercase |
| Governance or limits show "Unknown STALE" | Balance records expire after 300 s |

Treasury contract errors: 1 Auth, 2 Version, 3 Paused, 4 Expired, 5 Route, 6 Amount, 7 Budget, 8 Approval, 9 Replay, 10 Recipient, 11 Fee, 12 Evidence, 13 State, 14 Provider, 15 Capacity, 16 Resource, 17 Leg, 18 Quote.

## Known limits

- Treasury creation in the web takes one admin; `cfg_approve` needs a hand-typed sequence number.
- A browser that did not request the quote shows no amount before reservation.
- One Sepolia address links to only one organization.
- A Sepolia → Stellar quote with a `G` beneficiary is accepted but the mint goes to the treasury contract (fix pending).
- Mint detection needs the burn snapshot taken at dispatch; overlapping burns from one account can leave an intent `PENDING`.
- The TESTNET policy is single-asset: Sepolia → Stellar needs its own Sepolia USDC policy.

## Reclaim (2026-12-24, commit 613e756)

- Intent `496b986f-419d-4b17-bf2d-6eb9e90e64b6`: deposit rejected (vault pair with 0.5 USDC capacity), then reclaimed from the web to `RECLAIMED`.
- Sepolia reclaim: `0x2dc8dca36b22a668eeb139bfb44d0335772a4f22f4d826977143ae13ad835785`.
- Fixed: a Sepolia beneficiary could never retry or reclaim (migration 0034, `linked_by`; old address links need one relink), web compared the wrong beneficiary, indexer ignored `Reclaimed`.
- Retry was tested later, see below.

## Treasury setup, inbound and refusals (2026-12-24)

Web = the running build on `:3000`. Signing used the scripted test wallets.

### Sepolia to Stellar, complete from the web: intent `b6ddb1f8-6ebd-4ea8-8abf-c2d2a900076f`

No CLI mint and no manual SQL. Treasury `CD3UVLFBAQ4752GLAZFCAYMLTGOYJCAPDU327AHM7R3OM3VYQV35IGHH`, 1.1 USDC.

| Step | Transaction |
|---|---|
| Sepolia `depositForBurnWithHook` | `0x12745f85a5b0bfbca7f8fc97c34f384d3bf2f41811bb10ff115d86edb771d010` |
| Stellar `mint_and_forward` | `2abf6b87da8dd47b47807ebb0be2314bc14dce7c5a348293cef7af3f2459fed9` |

The quote lives 120 s. Approval and both Sepolia signatures must fit inside it, or the step is refused with `STALE_QUOTE`.

### New treasury and rails: `Recovery Drill Treasury`

Contract `CB64MD2LWZ2OUVJWY2HHWR2PGNWMLBALOLMUUCOFR4ECKJQ6OYUDUUA5`. Created and funded from the web (5 USDC, `e55fc1d50ef64f5ef96764b103c89a54fd9886e4a25c9fa8ad19acc4f5e44969`). Rails from `wire-cctp-rail.sh` with its own vault `0xF5d94c706482e18F17580542d98Cd9714F6fE180` (reference deposit capacity 1 USDC).

The setup card no longer deploys a rail that copies another treasury's vault. Funding stays disabled until the rail's vault answers `sourceTreasury()` with this treasury, and the card shows the script to run. This card change was unit tested, not clicked.

### Retry after a rejected deposit: intent `9981df96-4ef2-4eee-962b-7c2e18fca31e`

1.5 USDC against a 1 USDC deposit capacity. The capacity is immutable, so a retry can only be refused again.

| Step | Transaction |
|---|---|
| Sepolia mint | `0x75a77f1dfab7e58e3fff6f927b6690d6a8cf7092c11c7c46311a79b357697b95` |
| Apply deposit, `Rejected(15)` | `0x7f8cae3246b5562038d6789443c438148198efac31d58c30e248e4dce040d227` |
| Retry, attempt 2, `Rejected(15)` | `0x596e6d954cb7d69ed088572070f72cc11498a7534e2bd51945189493ea30db52` |
| Reclaim after the retry | `0x449d3aea298e47d91962b01b94da51a15f2a1c5d70b1e10cbc878f577164e9fb` |

While the retry was unconfirmed, the recovery view refused another one (`mayRetry: false`, unknown submission).

After the retry receipt finalized, the merged indexer marked it applied, both actions reopened, and the claim was reclaimed.

Fixed on the way:

- A retry signed the wrong vault attempt and always reverted. The API now reads `claims().lastAttempt`.
- Nothing observed a Sepolia retry, so it stayed unconfirmed and blocked every further retry and reclaim. The indexer now closes it from its finalized receipt, reverted or mined. A dropped or replaced transaction still has no receipt and stays unknown.
- A claim beneficiary linked on another treasury of the same organization could not act (`NOT_CLAIM_BENEFICIARY`). The link now counts organization-wide.
- The selected treasury reverted to the first one on every page change.

The retry and the recovery fixes ran on a second API (`:8083`) and a second indexer built from this change. The `:8082` API and `:3000` web still run the old build.

### Refusals seen from the web

| Attempt | Result |
|---|---|
| 3.5 USDC quote | 422 `INVALID_AMOUNT`, testnet route limit is 2 USDC |
| Beneficiary not in the policy | 422 `POLICY_DENIED` |
| Quote older than 120 s | Create intent blocked, "Get a new quote." |
| Reserve above the daily cap | 422 `POLICY_DENIED` |

Not run live: a duplicate approval by one signer (the contract refuses it with `Replay`) and agent over-budget or revoked-grant proposals.

### Still blocked or open

- LayerZero and Axelar fresh transfers: no local identity held ORBLZ or ORBAX. Resolved on 2026-12-25 with new token sets (last run section).
- A second treasury cannot link a wallet already linked in the organization; the API answers with a generic 409. A quote without a linked account answers with a generic 400.

## Capacity gate, recovery and inbound resubmit (2026-12-25, scripted wallet)

Stellar signatures came from a Freighter stand-in and Sepolia signatures from a `cast` keystore. No browser extension wallet was driven. The stack was local (TLS front, API, web, indexer) on the Testnet operator data, built from `4ece048` plus the web fixes below, with the CAK6 CCTP rail that was wired before the redeploy now on `integration/full-orbit`. None of this was rerun against the redeployed rails.

### Deposit capacity gate, `Testnet Operating Treasury`

| Amount | Observed |
|---|---|
| 1.5 USDC | Quote carried `capacity` `{cap 1000000, netMin 1500000, netMax 1500000, status EXCEEDS}`, read from the real Sepolia deposit contract. The page showed "Over the cap" and "Signing blocked"; Create intent and Check policy were disabled. A direct `POST .../intents` with that quote returned 422 `DEPOSIT_OVER_CAPACITY`. No wallet signature was requested. |
| 1 USDC | `FITS`. Intent `6e78f4e4-2ea1-4435-979a-9dc8acecc6f9` completed. |

`6e78f4e4` transactions: approve `0xe44349cdcfb66ca0b61a0660791b9c9cc3fd8e1a5fbc882c928c7cbd822f7c89`, reserve `0xffe23ed9122aded587e9c9e3fae44f300f3983c213c3332c257a0e4385d4b53a`, dispatch `0xaae523dbf25e4776c929b4a489a01b0ee698d50238ffd0c1cd324386c7a8563b` (Stellar); mint `0x50a0c96bab111e78e7ff2249bc0d19509be690f67ad26af4058a0c1cf29a2fbf`, deposit `0x22ab7d4f4df71b961b0310cf71dbc217b72e004b838a035944708dddb8e0a00d` (Sepolia).

### Over-cap claim on `Recovery Drill Treasury`, intent `a3cf6f97-89e9-44f2-bb69-7c4be324d36a`

The merged app refuses to create this case, so the claim was made with the build from `6f08401` (before the gate): 1.5 USDC, mint `0x66f48d324d57094d2cd2fef0c8ae356e4dd4a4194007f8d1858e3b481e9ff0c9`, deposit `0xc99e94e10b447c5f917fbc1f1fc8eb1904dc0eab1d019b17885490d9bc876a76`, dispatch `0x5dcb00f44e487ef08e7c533e3beb4c2defb0acacd1c56bea8bdc91e69de49035`. The merged recovery screen read `claims()` from the treasury's own vault `0xF5d9…E180`, showed the capacity note and kept Retry disabled. The claim is still `RECOVERABLE` (1.5 USDC, not reclaimed).

Signed in as `w5-admin`, Reclaim was also disabled and the page did not say why. That member did not link the beneficiary address, and the capacity note replaced the `NOT_CLAIM_BENEFICIARY` reason. Fixed: both lines now show. Rechecked in the browser: `w5-admin` sees the capacity note and the beneficiary rule with both buttons disabled; `orb-admin`, who linked the address, sees Reclaim enabled and Retry disabled. Nothing was signed.

### Inbound dispatch prepared twice, `Inbound Drill Treasury`

Intent `5c128314-eaf0-4054-b6d8-425f1911b27a`. The wallet was asked to sign `depositForBurnWithHook` once and refused. The second Prepare returned 409 `SUBMISSION_UNKNOWN`, opened no wallet dialog, and the page showed: "A burn was already prepared for this intent and may have been sent. Check your Sepolia wallet and do not sign again. If nothing was sent, void this intent if it holds budget and create a new one." Nothing was burned. The ERC-20 allowance came from an earlier approve, `0xdc027c255e1307b33bd72ccfec2c4dbb9e115f7089e9cf03d41c9a3e9a6b5bcd`.

### Other findings

- Fixed: on an idle transfer page the Prepare button stayed enabled after the quote expired. Checked in the browser: enabled with 93 s left, disabled at expiry.
- Fixed: the browser Soroban RPC was hard-coded, so the end-to-end run left the machine. `NEXT_PUBLIC_ORBITRA_SOROBAN_RPC_URL` sets it.
- Fixed, not rechecked in the browser: the inbound page wording ("reserve", `Phase::Approve`, `SEPOLIA_MESSENGER`) and the 422 at intent creation that named an intent to void.
- Fixed, not rechecked in a running indexer: `balance unread ... simulate: error result` came from two Stellar accounts with no USDC trustline. The testnet RPC answered `HostError: Error(Contract, #13)` without the diagnostic text the code required, so the balance was not read as zero.

### Manual check with a real extension wallet (not done)

Use a build of the current branch, Freighter or another listed Stellar wallet on Testnet, and MetaMask on Sepolia. The Freighter account must be a member of the organisation with the role each step needs, and the approver must differ from the proposer.

1. New transfer, Stellar to Sepolia, gross `15000000` (1.5 USDC), Get quote. Expect "Over the cap", disabled Create intent, and no Freighter prompt.
2. Same with `10000000`. Create intent, Check policy, approve as the second member, then Prepare for reserve and dispatch within 120 s of the quote. Switch MetaMask to the beneficiary, Mint on Sepolia, then Apply deposit after RECEIVED (about 15 minutes). Expect COMPLETED.
3. Recovery, `Recovery Drill Treasury`: as the member who linked `0x0640…e296` (the `orb-admin` key), with MetaMask on that address. Expect the capacity note, Retry disabled, Reclaim enabled. Reclaiming returns 1.5 test USDC and consumes this fixture.
4. Sepolia to Stellar, `Inbound Drill Treasury`, gross `1000000`. Create and approve, Prepare (sign the ERC-20 approve if asked, then Prepare again), and press Reject in MetaMask on the burn. Press Prepare once more. Expect the "A burn was already prepared" message and no MetaMask prompt.

## LayerZero and Axelar in the web app (2026-12-25 and 2026-12-26 UTC)

Local instance in `TESTNET` mode with its own database, a scripted wallet (not a browser extension) and the indexer. Both treasuries were made with the web app's create flow. Each transfer was quoted, approved by a second member, reserved and dispatched in the app.

| Intent | Sent | Result in the app | Stellar dispatch | Sepolia delivery |
|---|---|---|---|---|
| LayerZero `f8ab1c9f` | 10 atomic ORBLZ | `COMPLETED` | [`0x8cd281aa…a48087`](https://stellar.expert/explorer/testnet/tx/8cd281aa87be33e20542072b51796839d8c7722480851f0eb4c99d0429a48087) | [`0x267973dd…b8b82a`](https://sepolia.etherscan.io/tx/0x267973ddd34bae2f7b766187f72aae541dbc61011a73c5c65426ac964bb8b82a) |
| Axelar `910636fa` | 1 atomic ORBAX | `COMPLETED` | [`0x59248f05…156d52`](https://stellar.expert/explorer/testnet/tx/59248f05d0acddb1214c7f10ac272baad4a5e050bf2e1820ce2765afea156d52) | [`0x535c79ca…0361bc`](https://sepolia.etherscan.io/tx/0x535c79caeaec0a6316e524668b3a1312a6472f46ce8dc951d1656fa0ea0361bc) |
| Axelar `9a7044fb` | 1 atomic ORBAX | `RECONCILIATION_REQUIRED` | [`0xd33e0846…8e2a66`](https://stellar.expert/explorer/testnet/tx/d33e08463d2bbea1a4e87ba99f3be4033e173204fa37a3e972f69641ec8e2a66) | [`0x5bf31f86…541152`](https://sepolia.etherscan.io/tx/0x5bf31f866429e3d6e86092b79ca47aac0dd2e9bd9ee2f7f8e9c54d2857541152) |

`9a7044fb` was delivered on Sepolia, but the decoder of that time disputed it. Its observe job is finished and the app has no action that closes an incident, so the run ended with it in that state and the database was not edited. Later on 2026-12-26, `orbitra-indexer resolve` ([Monitoring and recovery](/docs/operators/monitoring-and-recovery)) re-read the dispatch and the delivery from both chains and moved it to `COMPLETED` with 1 atomic ORBAX received.

Fixed during the run; before these, no transfer on either route could reach `COMPLETED`:

- The API refused to prepare a LayerZero or Axelar dispatch, because it read the destination network from an asset id that has none.
- An intent deadline could pass the next UTC midnight, which the treasury rejects.
- LayerZero Scan answers 404 for a Stellar transaction hash that starts with `0x`.
- The test OFT logs a five-argument `OFTReceived`; the observer looked for four.
- Stellar ITS wraps the transfer in `SendToHub`, which the Axelar decoder did not unwrap.
- The Sepolia `commandId` of a hub delivery is assigned by Axelar. It is read from Axelarscan's child message, not derived.
- A fresh database lacked migration `0015`, which the indexer needs.

Limits: the Axelar parent to child link and `commandId` come from Axelarscan. The destination log's source chain, sender, token, recipient and amount are checked on Sepolia. No signed record covers these transfers.

## Signed record

`evidence/e01/testnet/web-release.json` lists the CCTP transactions above, re-read on chain, signed with the Host A key.
Check it with `node scripts/web-evidence.mjs verify` (needs network access). Its limitations list says what it does not cover.
