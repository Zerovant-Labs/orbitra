import { CCTP_WEB_NOTE, CCTP_WEB_PROOFS } from "../../cctp-proof";
import { Card, Pill } from "../primitives";

// Copied from evidence/lead/live/L03.json and L04.json; test/judge.test.mjs fails if they drift.
export const HISTORICAL_PROOFS = [
  {
    id: "L03",
    title: "Completed deposit",
    observedAt: "2026-12-18T17:00:30Z",
    commit: "563cc69461721fc04ed391f0e806f5b3ff4a2f8f",
    limitations: "Testnet USDC only; Circle Iris sandbox attestation latency applies.",
    txs: [
      { step: "Stellar dispatch", hash: "fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a" },
      { step: "Sepolia vault receipt", hash: "0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e" },
      { step: "Reference deposit", hash: "0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1" },
      { step: "Withdraw", hash: "0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f" },
    ],
  },
  {
    id: "L04",
    title: "Rejected deposit, then reclaim",
    observedAt: "2026-12-18T17:00:30Z",
    commit: "563cc69461721fc04ed391f0e806f5b3ff4a2f8f",
    limitations: "Recovery reclaim applies strictly to outbound CCTP REFERENCE_DEPOSIT via OrbitraVault after timelock eligibility.",
    txs: [
      { step: "Stellar dispatch (over cap)", hash: "dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7" },
      { step: "Sepolia vault receipt", hash: "0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf" },
      { step: "Deposit rejected, claim kept", hash: "0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832" },
      { step: "Beneficiary reclaim", hash: "0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc" },
    ],
  },
] as const;

const explorer = (hash: string) =>
  hash.startsWith("0x") ? `https://sepolia.etherscan.io/tx/${hash}` : `https://stellar.expert/explorer/testnet/tx/${hash}`;

export function HistoricalProofPanel() {
  return (
    <section aria-labelledby="proof-title" className="stack">
      <Card>
        <Pill tone="brand">HISTORICAL TESTNET</Pill>
        <h2 id="proof-title" style={{ margin: "12px 0 6px" }}>
          Recorded transactions, separate from the simulation
        </h2>
        <p className="small">These records are not the INV-1042 example above. They are not a statement about current service health.</p>
      </Card>
      <Card>
        <h3>Paid through the web app</h3>
        <p className="small">{CCTP_WEB_NOTE} Each line names its own payment; they are not one story.</p>
        <ol>
          {CCTP_WEB_PROOFS.map((t) => (
            <li key={t.url}>
              {t.label} ({t.chain}):{" "}
              <a className="textlink" href={t.url} target="_blank" rel="noopener noreferrer" style={{ overflowWrap: "anywhere" }}>
                <code>{t.url.split("/tx/")[1]}</code>
              </a>
            </li>
          ))}
        </ol>
      </Card>
      {HISTORICAL_PROOFS.map((p) => (
        <Card key={p.id}>
          <h3>
            {p.id}: {p.title}
          </h3>
          <p className="small">
            Observed {p.observedAt} at revision {p.commit.slice(0, 7)}.
          </p>
          <ol>
            {p.txs.map((t) => (
              <li key={t.hash}>
                {t.step}:{" "}
                <a className="textlink" href={explorer(t.hash)} target="_blank" rel="noopener noreferrer" style={{ overflowWrap: "anywhere" }}>
                  <code>{t.hash}</code>
                </a>
              </li>
            ))}
          </ol>
          <p className="small">{p.limitations}</p>
        </Card>
      ))}
    </section>
  );
}
