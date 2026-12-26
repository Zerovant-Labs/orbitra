# Frequently asked questions

Answers to common operational and security questions about Tallyrail.

## Prerequisites

- Read [Limitations](/docs/security/limitations) before testing.

## Worked example

- **Can Tallyrail reverse a bridge transfer?** No. Once a source burn executes, the bridge transfer is final. Only an eligible funded `OrbitraVault` claim from outbound CCTP `REFERENCE_DEPOSIT` can be retried or reclaimed by its beneficiary.
- **Can an AI agent spend treasury funds autonomously?** No. Delegated agents only propose bounded operations within active grants; human administrators must approve and operators must sign dispatch.
- **Why do routes show Unavailable?** In `ORBITRA_MODE=LOCAL`, no live testnet proof has been published yet.

## Expected result

All claims match observed verification evidence.

## Failure path

If status shows `Unknown`, refresh or inspect `/status` before initiating any signed operation.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
