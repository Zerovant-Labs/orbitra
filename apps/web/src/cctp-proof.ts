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
