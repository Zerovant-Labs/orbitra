# SET-18 OFT and ITS recovery, researched separately

Basis: repo-pinned integration designs (LayerZero and Axelar docs/architecture) and a synthetic trace model (tests/e04/SET-18.json). Local only, TRIAL pending, no live proof; no provider behaviour was observed.

## OFT (LayerZero LockUnlock, Stellar <-> Sepolia)
Custody: source escrow locks 10.000000 ORBLZ at send; destination supply is minted only inside `lzReceive`.
Failure trace: PacketSent -> PacketVerified -> `lzReceive` reverts. Destination credit 0, escrow still 10.000000 locked, packet verified but unexecuted.
Recovery available: retry the same payload (payee fixed in payload, one-time by nonce), or delegate clear/skip, which burns the packet and leaves escrow locked with no refund. No compose, so no Tallyrail contract ever holds funds.

## ITS (Axelar, native token manager type 0)
Custody: source burns at `interchain_transfer`; destination mint happens in ITS execute after gateway approval.
Failure trace: burn -> gateway approve -> execute reverts. Destination credit 0, source already burned, no refund.
Recovery available: re-execute the approved message (payee fixed). A data transfer to a Tallyrail receiver (`executeWithInterchainToken`) could hold funds in an isolated claim, but H uses no additional data, so this is unproven.

## Verdict: NO-GO for both
Neither rail yields an authenticated, isolated claim with an exact one-time payout owned by Tallyrail. Provider retry is not a Tallyrail claim. Keep OFT and ITS recovery controls hidden (retry/reclaim in app, SDK and docs) until a live-proven path exists. ITS-with-data is the only candidate to research after TRIAL; OFT would need compose, which the route forbids.

Migration impact: docs/data only; prior readers unchanged.
