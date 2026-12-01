// Kong AI Gateway: the key travels in a header of its own (COCKPIT_KEY_HEADER names it), for the check and for the
// three tools. No test calls a real gateway; the key is a dummy.

import assert from "node:assert/strict";
import { test } from "node:test";
import { claudeCode, claudeEnv } from "../src/adapter/claude-code.ts";
import { codex, codexArgs } from "../src/adapter/codex.ts";
import { run } from "../src/adapter/claude-agent-sdk.ts";
import { checkEndpoint } from "../src/check.ts";
import { claudeCustomHeaders, keyHeader } from "../src/gateway.ts";
import { decide } from "../src/policy.ts";
import { setLanguage } from "../src/texts.ts";
import { TOKEN, adapterEnv, fakeBin, repo } from "./cli-helpers.ts";
import { collector, input, job, resultOk, sdkFake } from "./helpers.ts";

const ROUTE = "https://gateway.example.test/acme-route";
const KONG = { ANTHROPIC_BASE_URL: ROUTE, ANTHROPIC_AUTH_TOKEN: TOKEN, ANTHROPIC_MODEL: "claude-sonnet-5-5", COCKPIT_KEY_HEADER: "apikey" };
const KONG_CODEX = { OPENAI_BASE_URL: ROUTE, OPENAI_API_KEY: TOKEN, COCKPIT_MODEL: "gpt-test", COCKPIT_KEY_HEADER: "apikey", COCKPIT_PROVIDER: "codex" };

test("the key header must be a plain header name", () => {
  assert.equal(keyHeader({ COCKPIT_KEY_HEADER: " apikey " }), "apikey");
  assert.equal(keyHeader({ COCKPIT_KEY_HEADER: "X-Team-Key" }), "X-Team-Key");
  for (const bad of [undefined, "", "a b", "a:b", "a\nb", "x".repeat(101)]) {
    assert.equal(keyHeader({ COCKPIT_KEY_HEADER: bad }), null, String(bad));
  }
});

test("custom headers for Claude: name and key, only with an address and a clean key", () => {
  assert.deepEqual(claudeCustomHeaders(KONG), { ANTHROPIC_CUSTOM_HEADERS: `apikey: ${TOKEN}` });
  assert.deepEqual(claudeCustomHeaders({ ...KONG, COCKPIT_KEY_HEADER: undefined }), {});
  assert.deepEqual(claudeCustomHeaders({ ...KONG, ANTHROPIC_BASE_URL: "" }), {});
  assert.deepEqual(claudeCustomHeaders({ ...KONG, ANTHROPIC_AUTH_TOKEN: "a\nEvil: 1" }), {});
});

test("claude env: the header carries the key, the base address keeps its route path", () => {
  const e = claudeEnv({ PATH: "/bin", ...KONG }, "m");
  assert.equal(e.ANTHROPIC_BASE_URL, ROUTE);
  assert.equal(e.ANTHROPIC_CUSTOM_HEADERS, `apikey: ${TOKEN}`);
  assert.equal(e.COCKPIT_KEY_HEADER, undefined, "the setting itself is not passed on");
  // Standard endpoints keep today's environment.
  const plain = claudeEnv({ PATH: "/bin", ANTHROPIC_BASE_URL: "http://h:4000", ANTHROPIC_AUTH_TOKEN: TOKEN }, "m");
  assert.equal(plain.ANTHROPIC_CUSTOM_HEADERS, undefined);
});

test("claude code: the run gets the header in its environment and the key in no argument", async () => {
  const bin = fakeBin();
  const root = repo();
  bin.install("claude", { lines: [JSON.stringify({ type: "result", subtype: "success", is_error: false, result: "ok" })] });
  const { d } = adapterEnv(bin.dir, root, KONG);
  await claudeCode().run(job(), d);
  const seen = bin.seen();
  assert.equal(seen.env.ANTHROPIC_BASE_URL, ROUTE);
  assert.equal(seen.env.ANTHROPIC_CUSTOM_HEADERS, `apikey: ${TOKEN}`);
  assert.ok(!seen.args.join(" ").includes(TOKEN) && !seen.stdin.includes(TOKEN));
});

test("agent sdk: the run gets the header in its environment", async () => {
  const sdk = sdkFake([resultOk("ok")]);
  const s = collector();
  let t = 0;
  const git = async (a: string[]) => (a[0] === "rev-parse" ? "abc1234\n" : "");
  await run(job(), { sdk, sink: s.sink, git, input: input(), root: "/work", now: () => (t += 1000), env: KONG } as never);
  assert.equal(sdk.options!.env.ANTHROPIC_CUSTOM_HEADERS, `apikey: ${TOKEN}`);
  assert.ok(!JSON.stringify(s.e).includes(TOKEN));
});

test("codex: the provider names the header, the key stays in the environment", async () => {
  const args = codexArgs({ model: "m", plan: false, root: "/work", base: `${ROUTE}/v1`, keyHeader: "apikey" });
  assert.ok(args.includes('model_providers.cockpit.env_http_headers={ "apikey" = "OPENAI_API_KEY" }'));
  assert.ok(args.includes(`model_providers.cockpit.base_url="${ROUTE}/v1"`));
  assert.ok(!codexArgs({ model: "m", plan: false, root: "/work", base: "b" }).join(" ").includes("env_http_headers"));
  const bin = fakeBin();
  const root = repo();
  bin.install("codex", { lines: [JSON.stringify({ type: "turn.completed", usage: {} })] });
  const { d } = adapterEnv(bin.dir, root, KONG_CODEX);
  await codex().run(job(), d);
  const seen = bin.seen();
  assert.ok(seen.args.includes('model_providers.cockpit.env_http_headers={ "apikey" = "OPENAI_API_KEY" }'));
  assert.equal(seen.env.OPENAI_API_KEY, TOKEN);
  assert.ok(!seen.args.join(" ").includes(TOKEN));
});

test("the agent may not read the header variable either", () => {
  const r = { root: "/work", allowed: [], forbidden: [] };
  assert.equal(decide(r, "Bash", { command: "echo $ANTHROPIC_CUSTOM_HEADERS" }).behavior, "deny");
});

function seenCheck(status: number) {
  const calls: Array<{ url: string; headers: Record<string, string> }> = [];
  return { calls, fetch: async (url: string, init: { headers: Record<string, string> }) => (calls.push({ url, headers: init.headers }), { status }) };
}

test("check: the key goes in the named header and the route path stays", async () => {
  setLanguage("en");
  const s = collector();
  const f = seenCheck(200);
  const code = await checkEndpoint(KONG, s.sink, f.fetch);
  assert.equal(code, 0);
  assert.deepEqual(f.calls, [{ url: `${ROUTE}/v1/models`, headers: { apikey: TOKEN } }]);
  assert.deepEqual(s.e[0], { t: "check", reachable: true, key_ok: true, hint: "The endpoint answers from the container." });
  assert.ok(!JSON.stringify(s.e).includes(TOKEN));
});

test("check: no model list behind the route is a good answer", async () => {
  setLanguage("en");
  for (const status of [404, 405]) {
    const s = collector();
    const code = await checkEndpoint({ ...KONG, ANTHROPIC_BASE_URL: `${ROUTE}/v1/` }, s.sink, seenCheck(status).fetch);
    assert.equal(code, 0);
    assert.equal((s.e[0] as any).key_ok, true);
    assert.match((s.e[0] as any).hint, /has no model list/);
  }
  const f = seenCheck(404);
  await checkEndpoint({ ...KONG, ANTHROPIC_BASE_URL: `${ROUTE}/v1/` }, collector().sink, f.fetch);
  assert.equal(f.calls[0].url, `${ROUTE}/v1/models`, "no second /v1");
});

test("check: a wrong key and an unreachable gateway are still found out", async () => {
  setLanguage("en");
  for (const status of [401, 403]) {
    const s = collector();
    assert.equal(await checkEndpoint(KONG, s.sink, seenCheck(status).fetch), 1);
    assert.equal((s.e[0] as any).reachable, true);
    assert.equal((s.e[0] as any).key_ok, false);
  }
  const s = collector();
  const code = await checkEndpoint(KONG, s.sink, async () => {
    throw Object.assign(new Error("fetch failed"), { cause: { code: "ENOTFOUND" } });
  });
  assert.equal(code, 1);
  assert.equal((s.e[0] as any).reachable, false);
});

test("check for codex: same header, the address without /v1 gets exactly one", async () => {
  setLanguage("en");
  const f = seenCheck(404);
  const s = collector();
  assert.equal(await checkEndpoint({ ...KONG_CODEX, OPENAI_BASE_URL: `${ROUTE}/v1` }, s.sink, f.fetch), 0);
  assert.deepEqual(f.calls, [{ url: `${ROUTE}/v1/models`, headers: { apikey: TOKEN } }]);
  assert.match((s.e[0] as any).hint, /has no model list/);
});

test("check: other endpoints keep the bearer key and a 404 is no special case", async () => {
  setLanguage("en");
  const f = seenCheck(404);
  const s = collector();
  await checkEndpoint({ ANTHROPIC_BASE_URL: "https://litellm.example", ANTHROPIC_AUTH_TOKEN: TOKEN }, s.sink, f.fetch);
  assert.deepEqual(f.calls[0].headers, { authorization: `Bearer ${TOKEN}` });
  assert.match((s.e[0] as any).hint, /answers from the container/);
});
