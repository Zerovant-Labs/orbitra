# Directed routes
All rows testnet only. Environment identifiers differ from provider IDs. Runtime token names denote future deployment manifest entries. Missing endpoint IDs disable a pathway. DOC_VERIFIED covers documented protocol support only. Activation needs a matching deployment manifest, actual verification, approved release and healthy providers. Unlisted combinations including mainnet, USDT0 and generic messaging are UNSUPPORTED.

| Route | Operation | Asset | Provider IDs | Authority | Proof | Status | Owner |
|---|---|---|---|---|---|---|---|
| cctp-stellar-sepolia-usdc-v1 | TRANSFER_AND_ACTION | stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5 | [27, 0] | Soroban policy contract | nonce, transmitter receipt, USDC delta and Funded | DOC_VERIFIED / B01 | E03 |
| cctp-sepolia-stellar-usdc-v1 | TRANSFER | eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238 | [0, 27] | assisted EOA funding | nonce, mint_and_forward and SAC delta | DOC_VERIFIED / B01 | E03 |
| oft-stellar-sepolia-orblz-v1 | TRANSFER | runtime:ORBLZ:SAC | [40600, 40161] | Soroban policy contract | GUID, PacketDelivered and OFTReceived delta | UNVERIFIED / B02 | E04 |
| its-stellar-sepolia-orbax-v1 | TRANSFER | runtime:ORBAX:ITS | ['stellar-2026-q1-2', 'ethereum-sepolia'] | Soroban policy contract | command ID, token ID, ITS execution and token delta | UNVERIFIED / B03 | E05 |
