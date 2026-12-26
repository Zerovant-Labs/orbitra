import type { Metadata } from "next";
import { FIXTURE_SCENARIOS, getCanonicalRoutes, getCanonicalUrl, getOrbitraMode } from "../../src/docs";
import { RecoveryGraphic } from "../../src/ui/home/sections";
import { SettlementGraph } from "../../src/ui/marketing/how-graph";
import {
  AlertBox,
  Asset,
  BtnLink,
  Card,
  Icon,
  LiveBadge,
  Pill,
  PubSub,
  toRouteView,
} from "../../src/ui/marketing/kit";

export const metadata: Metadata = {
  title: "Follow a transfer | Tallyrail",
  description: "A signature starts a process. Final records show where it ended.",
  alternates: {
    canonical: getCanonicalUrl("/how-it-works"),
  },
};

const STAGES: [string, string, string][] = [
  [
    "Authorize",
    "shield",
    "An operator or bounded agent requests a deterministic quote and creates an intent binding the policy hash, route, gross amount, minimum net receipt, fee ceiling and deadline. Distinct admins sign the ORBITRA/APPROVE/1 digest before any reservation or debit is permitted.",
  ],
  [
    "Send",
    "transfer",
    "The operator reserves capacity and prepares the dispatch transaction. Before wallet broadcast, Tallyrail acquires a broadcast lease so interrupted responses enter SUBMISSION_UNKNOWN rather than risking a duplicate burn.",
  ],
  [
    "Receive",
    "checkcircle",
    "Independent observers track source finality, provider delivery (PENDING, DELAYED after 30 minutes, DELIVERED) and the actual destination token delta (RECEIVED).",
  ],
  [
    "Deposit",
    "layers",
    "On outbound CCTP REFERENCE_DEPOSIT intents, OrbitraVault.receiveCctp verifies the 92-byte ORB1 hook and credits the claim slot. Calling execute invokes ReferenceDeposit.deposit (COMPLETED on success, ACTION_FAILED if rejected). Direct credit routes finish on verified delivery.",
  ],
  [
    "Resolve",
    "recovery",
    "When a deposit fails capacity checks or stays unexecuted for 24 hours, the claim becomes RECOVERABLE. The named beneficiary alone can retry or reclaim 100% of the funded net amount (RECLAIMED). Contradictory proof halts spends in RECONCILIATION_REQUIRED.",
  ],
];

export default function HowItWorksPage() {
  const recoverable = FIXTURE_SCENARIOS.find((s) => s.id === "recoverable") ?? FIXTURE_SCENARIOS[1];
  const mode = getOrbitraMode();
  const isTestnet = mode === "TESTNET";
  const routes = getCanonicalRoutes(mode).map(toRouteView);
  // One rail per provider: the outbound route of each provider.
  const rails = ["CCTP_V2", "LZ_OFT_V2", "AXELAR_ITS"]
    .map((k) => routes.find((r) => r.providerKey === k && r.from === "Stellar"))
    .filter((r): r is NonNullable<typeof r> => Boolean(r));

  return (
    <div>
      <PubSub
        kicker="How it works"
        badges={
          <>
            <Pill tone="brand">Workflow · {mode}</Pill>
            <LiveBadge mode={mode} />
          </>
        }
        title="Follow a transfer"
        desc="A signature starts a process. Final records show where it ended. Five evidence gates separate authorization, submission, delivery, destination action and recovery."
        actions={
          <>
            <BtnLink href="/demo" primary>
              View testnet evidence <Icon name="play" />
            </BtnLink>
            <BtnLink href="/docs/concepts/intent-lifecycle">Intent lifecycle docs</BtnLink>
          </>
        }
      />
      <div className="wrap page-block">
        <div className="grid g2">
          <div className="stack">
            {STAGES.map(([title, icon, desc], n) => (
              <Card key={title} id={`stage-${title.toLowerCase()}`}>
                <div className="flex">
                  <div className="iconbox">
                    <Icon name={icon} size={20} />
                  </div>
                  <div>
                    <span className="small">Stage {n + 1}</span>
                    <h3>{title}</h3>
                  </div>
                </div>
                <p style={{ marginTop: 14 }}>{desc}</p>
              </Card>
            ))}
          </div>
          <div className="stack">
            <SettlementGraph rails={rails} modeLabel={isTestnet ? "Testnet" : mode} />
            {isTestnet ? null : (
              <RecoveryGraphic
                gross={recoverable.sourceGross}
                fee={recoverable.actualFee}
                claim={recoverable.claimRemaining}
                badge="Illustrative example"
              />
            )}
            <AlertBox title="Verification notice" tone="warn">
              {isTestnet
                ? "A provider acknowledgment alone does not establish successful destination action. Live execution is verified on Stellar Testnet and Ethereum Sepolia across CCTP V2, LayerZero OFT V2 and Axelar ITS."
                : "A provider acknowledgment alone does not establish successful destination action. CCTP is verified on testnet by CLI in both directions; the stages shown here use sample data."}
            </AlertBox>
          </div>
        </div>
      </div>
    </div>
  );
}
