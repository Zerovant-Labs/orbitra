# Full Orbit disclosure

Written 2026-12-25. Public testnet; unaudited; test assets only. A draft for the owner to check before any submission. Nothing has been submitted.

## Name

The project was named Orbitra until 2026-12-26 and is now Tallyrail. Git history, deployed contracts, package and crate names, and signed records keep the old name.

## Event facts

The [official rules page](https://dorahacks.io/hackathon/stellar-hacks-full-orbit/rules) answered 405 with a captcha on 2026-12-25, so it was **not read**. The facts below come from third parties. Confirm them on the organizer's page.

| Fact | Value | Source |
| :--- | :--- | :--- |
| Submission period | 2026-12-14 16:00 UTC to 2026-12-29 20:00 UTC | [web3voyager](https://web3voyager.com/event/stellar-hacks-full-orbit); same dates recorded in this repository on 2026-12-19 |
| Prior work | Only work done during the submission period counts | web3voyager and [DevGrants Daily](https://devgrantsdaily.com/items/2026-12-11-stellar-hacks-full-orbit/) (says it checked the organizer page on 2026-12-24) |
| Required | Public repository with source and README; deployment on Stellar testnet or mainnet; contract IDs or transaction hashes; run instructions (DevGrants says instructions or a live link) | Both |
| Video | Optional; no length found | web3voyager |
| Judging | Working product 30, innovation 25, market fit 25, code quality 20 | Both |
| Overlap with other events | No statement found | Neither source |

## Earlier snapshot

`6f52297` (2026-12-21T05:19:46+07:00, 2026-12-20T22:19:46Z) is named by the Full Orbit plan as the last commit before the Build Your Bridge cutoff. It is **not a verified submission tag**, and the repository itself holds no Build Your Bridge record. At that commit `docs/hackathon/` already held a Full Orbit submission package.

The first commit in history, `8957cd7`, is dated 2026-12-15T23:38:47+05:30, after the submission period opened. Git dates are set by the author's machine and do not prove when work was done.

## Already there at `6f52297`

- Soroban `treasury-policy`, `rail-cctp`, `rail-layerzero` and `rail-axelar`; Sepolia settlement and OFT contracts.
- Rust API, indexer, agent, SDK and rail crates; TypeScript SDK and generated types.
- Web app with transfers, approvals, policies and recovery screens; public pages and docs.
- 8 migration files. R2.1 testnet proofs `L01` to `L08`.

## Changed from `6f52297` to `main` (`6f08401`, 2026-12-25)

755 commits: Ayush Verma 754, Dimank92 1. 1243 files, 228681 lines added, 19237 removed. These totals include evidence, planning records, specs and generated files, so they are not a measure of product code.

| Area | Files | Added | Removed |
| :--- | ---: | ---: | ---: |
| `crates/` | 63 | 50205 | 6229 |
| `tests/` | 75 | 27127 | 1077 |
| `contracts/` | 12 | 10792 | 87 |
| `apps/web/` | 162 | 10452 | 5416 |
| `migrations/` | 25 | 1684 | 0 |
| `packages/` | 10 | 37314 | 3950 |
| `spec/` | 11 | 33880 | 1442 |
| `docs/` | 131 | 2233 | 803 |
| `evidence/` | 388 | 14108 | 0 |
| Planning records | 325 | 39168 | 13 |

Merged through PRs 39 to 49. New since the snapshot include the `/judge` and `/verify` pages, the R4 policy and settlement work, and the web-run CCTP and recovery fixes. See the [version matrix](VERSIONS.md) and [web verification record](testing/web-verification.md) for what each run did and did not prove.

Before the snapshot, `git log` shows 168 commits: Dimank92 and DimanK92 146, Ayush Verma 21, Tallyrail Host A 1. "Tallyrail Host A" is a host machine label for Ayush Verma (owner confirmed, 25 December); `.mailmap` records this. Git names are not a team list; the owner must confirm who to credit.

## Full Orbit pass (started 2026-12-25)

Public settlement receipt and deposit preflight: contract frozen, [checked locally](SETTLEMENT_RECEIPT.md), not on the public site. Status is in the [task register](testing/full-orbit-status.md).

## Reproduce

```sh
git log --format=%an 6f52297..6f08401 | sort | uniq -c
git diff --shortstat 6f52297 6f08401
```

## Owner decisions before submitting

1. Read the official rules and confirm the facts above.
2. Confirm whether Tallyrail was entered in Build Your Bridge, with the submitted commit, and whether entering it again is allowed.
3. Confirm contributor names and roles.
