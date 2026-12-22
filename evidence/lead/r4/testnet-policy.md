# Testnet treasury-policy run

23 December 2026, Stellar testnet, contract source at a021680 with the deploy script fix that follows it.

- Policy contract: `CD3F2BXOZAZ3G6K7PJURHZWWMI7SME5AE3ND4HSIH3SFZVOCFSKE72KQ`
- Optimized WASM hash: `4c321196433fe3b44d36094751b373800c64ba836ebaddde777c13df8c185985` (118742 bytes; the raw build is 219686, over the 131072 limit)
- Transactions: `84710089eb62538bc8f5759db808d3d66b92ab1847688c6ff6a281bf18eb81da`, `27b9a2004d95b3a1dc87d550cede9ef5d467c74e03ad7500e59e940a7634a1d7`
- `pin_wasm` succeeded.
- An outsider `set_pause` failed at simulation with contract error 1. No failed transaction reached the ledger.

Not done: upgrade and rollback (needs a second compatible policy WASM), any rail wiring (the CCTP slot is a reserved address with nothing deployed), Sepolia deployment, any transfer. No gate changes state.
