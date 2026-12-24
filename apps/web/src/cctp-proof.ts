// Separate from docs.ts so client components can import it (docs.ts reads the filesystem).
// evidence/e01/testnet/cctp-live.md: contracts driven by CLI, not by this API or web app.
export const CCTP_VERIFIED_NOTE = "CCTP verified on testnet by CLI, both directions.";
export const CCTP_CLI_PROOFS = [
  ["Stellar to Sepolia: dispatch", "Stellar", "https://stellar.expert/explorer/testnet/tx/f72160cfbf26c3e16d2bb90a93611fcf14852eb3b165f9088c09f3af8efdccc0"],
  ["Stellar to Sepolia: deposit applied", "Sepolia", "https://sepolia.etherscan.io/tx/0xa1b83993774041cd782b50449e9d94d47e081651f39f68630e539eb8aa0085c2"],
  ["Deposit rejected, claim reclaimed", "Sepolia", "https://sepolia.etherscan.io/tx/0x541e4ea190d22f170db0053ca8b437da880705093777dfc4cc5ca39a4f1874bd"],
  ["Sepolia to Stellar: burn", "Sepolia", "https://sepolia.etherscan.io/tx/0x50bb4e6dd35d4a90cc9edc350b7918c9a28fb10a0e92eae03724344fdc200d19"],
  ["Sepolia to Stellar: mint and forward", "Stellar", "https://stellar.expert/explorer/testnet/tx/8156acc6f7af8a36c8677ea6b8c52f63b63d68635f0e6630ab5128e055861e0b"],
].map(([label, chain, url]) => ({ label, chain, url }));

// evidence/e01/testnet/cctp-web.md
export const CCTP_WEB_NOTE =
  "Test tokens only. A scripted wallet signed. In the Sepolia to Stellar run the Stellar mint was sent outside the app.";
export const CCTP_WEB_PROOFS = [
  ["Payout 7f4d62b8: dispatch", "Stellar", "https://stellar.expert/explorer/testnet/tx/d468fe5fa5da2a665350b41d75d605b0fa50fa6f6c743e426c5d81300b17e4a9"],
  ["Payout 7f4d62b8: mint", "Sepolia", "https://sepolia.etherscan.io/tx/0x6f7d6fe3ba93450a5a9baba6510590d4a8ff96d3fad10cacfe35554aa028bf5f"],
  ["Payout 7f4d62b8: deposit", "Sepolia", "https://sepolia.etherscan.io/tx/0xb2224a8b49e40e1d4f5cde13a4314e29058ddfbd2a630ab1431fa2540fa9b951"],
  ["Payout af31e06c: mint", "Sepolia", "https://sepolia.etherscan.io/tx/0x3d2fe203a47121727ad5f83c53b43618e2fa1bb91665e8e8277be9003523f005"],
  ["Payout af31e06c: deposit", "Sepolia", "https://sepolia.etherscan.io/tx/0xf2ee0c9521e70d2096bab1fd05bc8b1655725b83c26724d899bdfa58af969ba2"],
  ["Recovery 496b986f (separate low-cap vault): mint", "Sepolia", "https://sepolia.etherscan.io/tx/0x47ca355c04a70bf020df97740b95bc9234168f3b5769c65877abc039714ea255"],
  ["Recovery 496b986f (separate low-cap vault): deposit rejected", "Sepolia", "https://sepolia.etherscan.io/tx/0x31139243931ee98d9aadd47c4cfdf79f43467294feb800f5cfa2cf255de29722"],
  ["Recovery 496b986f (separate low-cap vault): reclaim", "Sepolia", "https://sepolia.etherscan.io/tx/0x2dc8dca36b22a668eeb139bfb44d0335772a4f22f4d826977143ae13ad835785"],
  ["Inbound 4399e07c: burn", "Sepolia", "https://sepolia.etherscan.io/tx/0x7cb90a4cf90ea7bc2d858db19fc7f383c5977ecc328a67189122fbe0cf07accf"],
  ["Inbound 4399e07c: mint and forward, sent by CLI", "Stellar", "https://stellar.expert/explorer/testnet/tx/096402b39742faab580e89cfe8dcb93096ffbfd805b2ae2cbe67c111081e4670"],
].map(([label, chain, url]) => ({ label, chain, url }));

/** Real reclaim offered on /verify and the home page: 1 USDC on a separate low-capacity vault, not the manifest vault. */
export const RECLAIM_EXAMPLE = "0x2dc8dca36b22a668eeb139bfb44d0335772a4f22f4d826977143ae13ad835785";
