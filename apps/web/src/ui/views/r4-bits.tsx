"use client";

import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { OrbitraR3Client, type R3MutationOptions } from "@orbitra/sdk/r3";
import { useTreasury } from "../../client";
import { buildBody, factView, idempotencyKeys, r4Failure, type R4Failure, type R4Field } from "../../r4";
import { AppFrame } from "../app-shell";
import { AlertBox, Button, Card, CardHead, Empty, Field, Kv, Pill } from "../primitives";

export type R4Ctx = { r3: () => OrbitraR3Client; treasuryId: string; role: string };
type Load<T> = { kind: "loading" } | { kind: "ready"; data: T } | { kind: "failed"; failure: R4Failure };

/** Session-backed context, or null when signed out. No session means no data: there is no fixture fallback in any mode. */
function useR4Ctx(): R4Ctx | null {
  const { state, getSessionClient } = useTreasury();
  const treasuryId = state.activeTreasuryId;
  const r3 = useCallback(
    () =>
      new OrbitraR3Client({
        baseUrl: window.location.origin,
        origin: window.location.origin,
        csrf: getSessionClient()?.getCsrfToken(),
      }),
    [getSessionClient],
  );
  return state.sessionAuthenticated && treasuryId ? { r3, treasuryId, role: state.role } : null;
}

/** For cards added to a screen that has its own frame: nothing renders while signed out. */
export function R4Only({ children }: { children: (ctx: R4Ctx) => ReactNode }) {
  const ctx = useR4Ctx();
  return ctx ? <div className="stack" key={ctx.treasuryId}>{children(ctx)}</div> : null;
}

/** Frame plus sign-in gate. */
export function R4Page({ title, description, children }: { title: string; description: string; children: (ctx: R4Ctx) => ReactNode }) {
  const ctx = useR4Ctx();
  const { state } = useTreasury();
  return (
    <AppFrame title={title} description={description}>
      {ctx ? (
        // Keyed by treasury so no result or form value survives a switch.
        <div className="stack" key={ctx.treasuryId}>
          {children(ctx)}
        </div>
      ) : (
        <Card>
          <Empty
            icon="shield"
            title={state.sessionAuthenticated ? "No treasury yet" : "Sign in to read this page"}
            description={state.sessionAuthenticated ? "Create or select a treasury first. Nothing is shown without one." : "It needs an authenticated session on a treasury. Nothing is shown without one."}
          />
        </Card>
      )}
    </AppFrame>
  );
}

export function useLoad<T>(fetcher: () => Promise<T>) {
  const [load, setLoad] = useState<Load<T>>({ kind: "loading" });
  const [tick, setTick] = useState(0);
  const ref = useRef(fetcher);
  ref.current = fetcher;
  useEffect(() => {
    let cancelled = false;
    setLoad({ kind: "loading" });
    ref.current().then(
      (data) => !cancelled && setLoad({ kind: "ready", data }),
      (e) => !cancelled && setLoad({ kind: "failed", failure: r4Failure(e) }),
    );
    return () => {
      cancelled = true;
    };
  }, [tick]);
  return { load, reload: useCallback(() => setTick((n) => n + 1), []) };
}

export function FailureNotice({ failure }: { failure: R4Failure }) {
  const title = {
    forbidden: "Not permitted",
    notfound: "Not found in this treasury",
    refused: "Refused by the service",
    unknown: "Outcome unknown",
  }[failure.kind];
  return (
    <AlertBox title={`${title} (${failure.code})`} tone={failure.kind === "unknown" ? "warn" : "error"} role="alert">
      {failure.message} {failure.nextStep}
    </AlertBox>
  );
}

export function Loaded<T>({ title, state, children }: { title: string; state: { load: Load<T>; reload: () => void }; children: (data: T) => ReactNode }) {
  const { load, reload } = state;
  return (
    <Card>
      <CardHead title={title} action={<Button onClick={reload}>Reload</Button>} />
      {load.kind === "loading" ? <Empty icon="activity" title="Loading" description="Reading the service." /> : null}
      {load.kind === "failed" ? <FailureNotice failure={load.failure} /> : null}
      {load.kind === "ready" ? children(load.data) : null}
    </Card>
  );
}

export function FactRow({ label, fact }: { label: string; fact: Parameters<typeof factView>[0] }) {
  const v = factView(fact);
  return (
    <Kv label={label}>
      {v.known ? <span className="mono">{v.text}</span> : <Pill tone="warn">{v.text}</Pill>} <small>{v.detail}</small>
    </Kv>
  );
}

export function Json({ value }: { value: unknown }) {
  return <pre className="mono" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>{JSON.stringify(value, null, 2)}</pre>;
}

export type R4Action = {
  id: string;
  label: string;
  note?: string;
  fields: readonly R4Field[];
  roles: readonly string[];
  /** Reads send no idempotency key and do not reload the page. */
  read?: boolean;
  run: (body: any, mutation: R3MutationOptions) => Promise<unknown>;
};

export function ActionForm({
  title,
  actions,
  role,
  onDone,
  result: renderResult,
}: {
  title: string;
  actions: readonly R4Action[];
  role: string;
  onDone?: () => void;
  result?: (data: any) => ReactNode;
}) {
  const [id, setId] = useState(actions[0].id);
  const [values, setValues] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const [outcome, setOutcome] = useState<{ data: unknown } | { failure: R4Failure } | { invalid: string } | null>(null);
  const keys = useRef(idempotencyKeys());
  const action = actions.find((a) => a.id === id) ?? actions[0];
  const allowed = action.roles.includes(role);
  const prefix = `r4-${title.replace(/\W+/g, "-")}`;

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    let body: Record<string, unknown>;
    try {
      body = buildBody(action.fields, values);
    } catch (err) {
      setOutcome({ invalid: (err as Error).message });
      return;
    }
    const signature = JSON.stringify([action.id, body]);
    setBusy(true);
    setOutcome(null);
    try {
      const data = await action.run(body, action.read ? {} : { idempotencyKey: keys.current.for(signature) });
      keys.current.settle(signature);
      setOutcome({ data });
      if (!action.read) onDone?.();
    } catch (err) {
      const failure = r4Failure(err);
      keys.current.settle(signature, failure);
      setOutcome({ failure });
    } finally {
      setBusy(false);
    }
  }

  return (
    <Card>
      {/* Closed by default so a page of operations reads as a list of tasks. */}
      <details className="task">
      <summary>
        <CardHead title={title} action={<Pill tone={actions.every((a) => a.read) ? "info" : ""} dot={false}>{actions.every((a) => a.read) ? "Read" : "Change"}</Pill>} />
      </summary>
      <form className="form-grid" onSubmit={submit}>
        {actions.length > 1 ? (
          <Field label="Action" htmlFor={`${prefix}-action`} full>
            <select
              id={`${prefix}-action`}
              value={id}
              disabled={busy}
              onChange={(e) => {
                setId(e.target.value);
                setValues({});
                setOutcome(null);
              }}
            >
              {actions.map((a) => (
                <option key={a.id} value={a.id}>{a.label}</option>
              ))}
            </select>
          </Field>
        ) : null}
        {action.fields.map((f) => {
          // A field named "action" must not take the action picker's id.
          const inputId = `${prefix}-${f.name === "action" ? "action-value" : f.name}`;
          const common = {
            id: inputId,
            value: values[f.name] ?? "",
            disabled: busy,
            onChange: (e: { target: { value: string } }) => setValues((v) => ({ ...v, [f.name]: e.target.value })),
          };
          const options = f.type === "bool" ? ["true", "false"] : f.options;
          return (
            <Field key={`${action.id}-${f.name}`} label={f.optional ? `${f.label} (optional)` : f.label} htmlFor={inputId} help={f.help} full={f.type === "json"}>
              {options ? (
                <select {...common}>
                  <option value="">Select</option>
                  {options.map((o) => (
                    <option key={o} value={o}>{o}</option>
                  ))}
                </select>
              ) : f.type === "json" ? (
                <textarea rows={4} {...common} />
              ) : (
                <input {...common} inputMode={f.type === "int" ? "numeric" : undefined} />
              )}
            </Field>
          );
        })}
        <div className="field full">
          {action.note ? <span className="help">{action.note}</span> : null}
          {!allowed ? <span className="help">Needs role {action.roles.join(" or ")}. Your role is {role}.</span> : null}
          <Button type="submit" disabled={busy || !allowed}>{busy ? "Waiting for the service" : action.label}</Button>
        </div>
      </form>
      {outcome && "invalid" in outcome ? <AlertBox title={outcome.invalid} tone="warn" role="alert" /> : null}
      {outcome && "failure" in outcome ? (
        <>
          <FailureNotice failure={outcome.failure} />
          {outcome.failure.kind === "unknown" && !action.read ? (
            <p>It may or may not have been recorded. Reload the lists first. Sending the same values again reuses the same request key.</p>
          ) : null}
        </>
      ) : null}
      {outcome && "data" in outcome ? (renderResult ? renderResult(outcome.data) : <Json value={outcome.data} />) : null}
      </details>
    </Card>
  );
}
