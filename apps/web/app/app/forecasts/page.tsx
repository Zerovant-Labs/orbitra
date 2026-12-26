import type { Metadata } from "next";
import { AppShellProvider } from "../../../src/controls";
import { ForecastsView } from "../../../src/ui/views/c06";

export const metadata: Metadata = {
  title: "Forecasts | Tallyrail",
  description: "Advisory forecasts and their backtest.",
  robots: { index: false, follow: false },
};

export default function Page() {
  return (
    <AppShellProvider>
      <ForecastsView />
    </AppShellProvider>
  );
}
