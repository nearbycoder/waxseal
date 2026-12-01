/**
 * Cloudflare Workers entry point (wrangler.toml: main = "src/worker.ts").
 * Needs the KV binding LICENSES and the variables listed in PAYMENTS.md. No nodejs_compat flag.
 */
import { handle, type Env } from "./handler.ts";

interface ExecutionContextLike {
  waitUntil(promise: Promise<unknown>): void;
}

export default {
  fetch(request: Request, env: Env, ctx: ExecutionContextLike): Promise<Response> {
    return handle(request, env, {
      // Set by Cloudflare's edge for every request; clients cannot forge it.
      clientIp: request.headers.get("CF-Connecting-IP"),
      waitUntil: (promise) => ctx.waitUntil(promise),
    });
  },
};
