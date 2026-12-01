// Check mode: does the container reach the model endpoint? A single fetch of the model list,
// without a model call and without cost. The key comes from the environment and is never printed.
//
// Provider `codex` asks the OpenAI-compatible endpoint instead: `OPENAI_BASE_URL` (or directly
// `https://api.openai.com`) with `Authorization: Bearer <OPENAI_API_KEY>`.
//
// * With ANTHROPIC_BASE_URL (proxy such as LiteLLM, another compatible endpoint): `Authorization: Bearer`.
// * Without an address, with ANTHROPIC_API_KEY (directly at Anthropic): `x-api-key` and `anthropic-version`.
// * At a Kong gateway (`COCKPIT_KEY_HEADER` names the header): the key goes in that header instead of the bearer
//   token. Kong often has no model list, so a 404 or 405 behind the route is a good answer: the gateway looks
//   at the key before it looks at the path, so a wrong key (401/403) and an unreachable host still show up.
//
// The `hint` of the event is read by a person: it goes through `texts.ts`, in the language of the job.

import type { Sink } from "./event.ts";
import { keyHeader } from "./gateway.ts";
import { tx } from "./texts.ts";

export type Fetch = (url: string, init: { headers: Record<string, string>; signal: AbortSignal }) => Promise<{ status: number }>;

const ANTHROPIC_API = "https://api.anthropic.com";
const ANTHROPIC_VERSION = "2023-06-01";
const OPENAI_API = "https://api.openai.com";

const realFetch: Fetch = (u, i) => globalThis.fetch(u, { ...i, redirect: "manual" });

/** What one check asks: where, with which headers, and how the endpoint is called in the hints. */
interface Probe {
  url: string;
  headers: Record<string, string>;
  /** Subject form (answers) and object form (cannot reach) of the endpoint's name. */
  who: string;
  whoObject: string;
  /** A Kong gateway: a 404 or 405 only means that there is no model list. */
  kong: boolean;
}

/** `<base>/v1/models`; a Kong route that already ends in `/v1` is not given a second one. */
function modelsUrl(base: string, kong: boolean): string {
  return kong && base.endsWith("/v1") ? `${base}/models` : `${base}/v1/models`;
}

/** The headers that carry the key: the Kong header, or the bearer key. */
function keyHeaders(env: Record<string, string | undefined>, key: string): { headers: Record<string, string>; kong: boolean } {
  const name = keyHeader(env);
  return name ? { headers: { [name]: key }, kong: true } : { headers: { authorization: `Bearer ${key}` }, kong: false };
}

export async function checkEndpoint(
  env: Record<string, string | undefined>,
  sink: Sink,
  fetch: Fetch = realFetch,
): Promise<number> {
  if ((env.COCKPIT_PROVIDER ?? "").trim() === "codex") return checkOpenai(env, sink, fetch);
  const address = (env.ANTHROPIC_BASE_URL ?? "").replace(/\/+$/, "");
  const direct = !address && !!env.ANTHROPIC_API_KEY;
  if (!address && !direct) {
    sink({ t: "check", reachable: false, key_ok: false, hint: tx("check_no_endpoint") });
    return 1;
  }
  if (direct) {
    const headers = { "x-api-key": env.ANTHROPIC_API_KEY ?? "", "anthropic-version": ANTHROPIC_VERSION };
    return run({ url: `${ANTHROPIC_API}/v1/models`, headers, who: "Anthropic", whoObject: "Anthropic", kong: false }, sink, fetch);
  }
  const { headers, kong } = keyHeaders(env, env.ANTHROPIC_AUTH_TOKEN ?? "");
  return run({ url: modelsUrl(address, kong), headers, who: tx("check_endpoint_subject"), whoObject: tx("check_endpoint_object"), kong }, sink, fetch);
}

/** Check mode for Codex: `GET <base>/v1/models` with the key from `OPENAI_API_KEY`. */
async function checkOpenai(env: Record<string, string | undefined>, sink: Sink, fetch: Fetch): Promise<number> {
  const address = (env.OPENAI_BASE_URL ?? "").replace(/\/+$/, "").replace(/\/v1$/, "");
  if (!env.OPENAI_API_KEY) {
    sink({ t: "check", reachable: false, key_ok: false, hint: tx("check_no_openai_key") });
    return 1;
  }
  if (!address) {
    const headers = { authorization: `Bearer ${env.OPENAI_API_KEY}` };
    return run({ url: `${OPENAI_API}/v1/models`, headers, who: "OpenAI", whoObject: "OpenAI", kong: false }, sink, fetch);
  }
  const { headers, kong } = keyHeaders(env, env.OPENAI_API_KEY);
  return run({ url: `${address}/v1/models`, headers, who: tx("check_endpoint_subject"), whoObject: tx("check_endpoint_object"), kong }, sink, fetch);
}

/** Asks the endpoint once and reports what it found. Returns the exit code (0 = reachable and the key is accepted). */
async function run(probe: Probe, sink: Sink, fetch: Fetch): Promise<number> {
  const ac = new AbortController();
  const deadline = setTimeout(() => ac.abort(), 10_000);
  try {
    const r = await fetch(probe.url, { headers: probe.headers, signal: ac.signal });
    const keyOk = r.status !== 401 && r.status !== 403;
    const noList = probe.kong && (r.status === 404 || r.status === 405);
    const who = probe.who;
    sink({
      t: "check",
      reachable: true,
      key_ok: keyOk,
      hint: !keyOk ? tx("check_key_refused", { who, status: r.status }) : noList ? tx("check_no_list", { who }) : tx("check_answers", { who }),
    });
    return keyOk ? 0 : 1;
  } catch (e) {
    const reason = ac.signal.aborted ? tx("check_no_answer") : (e as Error & { cause?: { code?: string } }).cause?.code ?? (e as Error).message;
    sink({ t: "check", reachable: false, key_ok: false, hint: tx("check_unreachable", { who: probe.whoObject, reason }) });
    return 1;
  } finally {
    clearTimeout(deadline);
  }
}
