# CCTP transfers through the web app, testnet, 2026-12-23 and 2026-12-24

Stellar Testnet and Ethereum Sepolia. Test tokens only. Read back as successful from Horizon and the Sepolia RPC.

Limits: a scripted browser wallet signed (no real browser extension). In the Sepolia to Stellar run the
Stellar mint was sent outside the app, and the intent was reset in a database copy before it completed.
Full record: docs/testing/web-verification.md.

## Stellar to Sepolia through the web app, intent 7f4d62b8 (1 USDC, COMPLETED)

| Step | Network | Transaction |
|---|---|---|
| Dispatch | Stellar | `d468fe5fa5da2a665350b41d75d605b0fa50fa6f6c743e426c5d81300b17e4a9` |
| Mint | Sepolia | `0x6f7d6fe3ba93450a5a9baba6510590d4a8ff96d3fad10cacfe35554aa028bf5f` |
| Deposit | Sepolia | `0xb2224a8b49e40e1d4f5cde13a4314e29058ddfbd2a630ab1431fa2540fa9b951` |

## Stellar to Sepolia through the web app, intent af31e06c (COMPLETED)

| Step | Network | Transaction |
|---|---|---|
| Mint | Sepolia | `0x3d2fe203a47121727ad5f83c53b43618e2fa1bb91665e8e8277be9003523f005` |
| Deposit | Sepolia | `0xf2ee0c9521e70d2096bab1fd05bc8b1655725b83c26724d899bdfa58af969ba2` |

## Rejected deposit, then reclaim from the web app, intent 496b986f (RECLAIMED)

| Step | Network | Transaction |
|---|---|---|
| Mint | Sepolia | `0x47ca355c04a70bf020df97740b95bc9234168f3b5769c65877abc039714ea255` |
| Deposit rejected | Sepolia | `0x31139243931ee98d9aadd47c4cfdf79f43467294feb800f5cfa2cf255de29722` |
| Reclaim | Sepolia | `0x2dc8dca36b22a668eeb139bfb44d0335772a4f22f4d826977143ae13ad835785` |

## Sepolia to Stellar, intent 4399e07c (1 USDC, COMPLETED with one manual step)

| Step | Network | Transaction |
|---|---|---|
| Burn | Sepolia | `0x7cb90a4cf90ea7bc2d858db19fc7f383c5977ecc328a67189122fbe0cf07accf` |
| Mint and forward, sent by CLI | Stellar | `096402b39742faab580e89cfe8dcb93096ffbfd805b2ae2cbe67c111081e4670` |
