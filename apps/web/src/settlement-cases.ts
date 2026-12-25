// Dated public-testnet snapshots. Always shown as RECORDED, never substituted for a failed live read.
import rejection from "../../../spec/fixtures/public-settlement/recovered-rejection.json";
import applied from "../../../spec/fixtures/public-settlement/applied.json";
import type { SettlementReceipt } from "./settlement";

export const RECORDED_REJECTION = rejection as unknown as SettlementReceipt;
export const RECORDED_APPLIED = applied as unknown as SettlementReceipt;
