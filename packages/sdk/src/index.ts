export type { components, operations, paths } from "@orbitra/generated-types";

export class OrbitraUnavailableError extends Error {
  readonly code = "DEPENDENCY_UNAVAILABLE";

  constructor() {
    super("Orbitra SDK operations are unavailable in the foundation.");
    this.name = "OrbitraUnavailableError";
  }
}

export class Orbitra {
  async capabilities(): Promise<never> {
    throw new OrbitraUnavailableError();
  }
}
