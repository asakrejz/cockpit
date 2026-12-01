// A Kong AI Gateway takes the key in a header of its own instead of `Authorization: Bearer`. The backend names
// that header in `COCKPIT_KEY_HEADER` (a name, never the key); everything the tools and the check need from it
// is derived here, in one place.

/** An HTTP header name (RFC 9110 token), at most 100 characters. */
const HEADER_NAME = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]{1,100}$/;

/** The header that carries the key, or `null` for the usual bearer key (also for a value that is no header name). */
export function keyHeader(env: Record<string, string | undefined>): string | null {
  const name = (env.COCKPIT_KEY_HEADER ?? "").trim();
  return HEADER_NAME.test(name) ? name : null;
}

/**
 * `ANTHROPIC_CUSTOM_HEADERS` for Claude Code and the Agent SDK: `Name: key`. Only for an endpoint with an address
 * and a key; a key with a line break would smuggle a second header, so it is refused.
 */
export function claudeCustomHeaders(env: Record<string, string | undefined>): Record<string, string> {
  const name = keyHeader(env);
  const key = env.ANTHROPIC_AUTH_TOKEN ?? "";
  if (!name || !key || !(env.ANTHROPIC_BASE_URL ?? "").trim() || /[\r\n]/.test(key)) return {};
  return { ANTHROPIC_CUSTOM_HEADERS: `${name}: ${key}` };
}
