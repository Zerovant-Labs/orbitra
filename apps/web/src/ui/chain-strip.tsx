import { EthMark, StellarMark } from "./home/orbit-art";

/** Names the two networks Tallyrail runs on. A factual label, not a partnership claim. */
export function ChainStrip({ className = "" }: { className?: string }) {
  return (
    <div className={`chain-strip ${className}`}>
      <a href="https://stellar.org" target="_blank" rel="noopener noreferrer">
        <span className="chain-mark stellar"><StellarMark /></span>
        Stellar Testnet
      </a>
      <span aria-hidden="true">⇄</span>
      <a href="https://ethereum.org" target="_blank" rel="noopener noreferrer">
        <span className="chain-mark eth"><EthMark /></span>
        Ethereum Sepolia
      </a>
    </div>
  );
}
