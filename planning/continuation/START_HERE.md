# Orbitra continuation · R4 planning only

Start with [status](execution/control/status.md), [blockers](execution/control/blockers.md), [review](PLAN_REVIEW.md) and the newest entry in execution/control/events.jsonl. Product base 6f522971957bb5cc578a1d0421f6bba778f0e509, local planning/r4. No R4 implementation authority. No remote control or live transaction authorized. Ignore prior implementation release language for this continuation.

## Canonical path map

1. Read root AGENTS.md, [compact scope](source/ORBITRA_COMPACT.md), [decision corrections](decisions/ADR-R4-001-amend-r2-mandate.md) and [prior decisions](decisions/DECISIONS.md). Read [baseline](baseline.md) and [research](sources.md) for evidence. source/opus contains archival drafts, including incompatible YAML forms. Never load those as canonical input.
2. features.yaml owns all 131 rows. verification/legacy.yaml retains historical obligations. [System](architecture/system.md), [money](architecture/financial.md), [interfaces](architecture/interfaces.md), architecture/base-operations.yaml and architecture/additions.openapi.yaml define implementation semantics. Legacy spec remains unchanged until approval.
3. Read [journeys](product/journeys.md), product/permissions.yaml, [sitemap](ux/sitemap.md), [design](ux/design-system.md), ux/screens/ and ux/interaction-matrix.yaml for UI and user authority.
4. [Verification](verification/runbook.md), verification/scenarios/cases.yaml, verification/claims.yaml, verification/findings.yaml and [operations](operations/runbook.md) govern release. Original planning/verification and planning/security rules continue where consistent.
5. [Staffing](execution/staffing.md), execution/graph.yaml, ownership.yaml, schedules.yaml and gates-r4.yaml under execution/ govern release. Open execution/tasks/<ID>.md and execution/prompts/<lane>.md, plus the matching staffing prompt. Read only affected dependencies and changed evidence on resume.
6. Only L0 updates execution/control/. Before any replacement use [successor](execution/prompts/successor.md) and [coordinator](execution/prompts/coordinator-successor.md). Record checkpoints under execution/checkpoints/<task>/g<generation>.md. The control target is control/orbitra-next. Unpublished work is recoverable only from this machine.

## Verification

From repository root with pinned Python dependencies run `python3 planning/continuation/validate.py`, `python3 planning/continuation/verification/rehearse.py` and `shasum -a 256 planning/continuation/SHA256SUMS`. The R4 digest covers immutable planning inputs, excluding mutable control and task checkpoints. Check both Git SHA and digest. The original planning/ path is ignored for new files. Explicitly stage reviewed planning paths only. The seven initial control records are included in the local planning history. No implementation starts before founder release and host prerequisites.
