/** Storage implementations, config parsing, the Node env loader and the Workers entry point. */
import assert from "node:assert/strict";
import { mkdtemp, readFile, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { after, describe, it } from "node:test";
import { loadConfig } from "../src/config.ts";
import { utf8Encode } from "../src/encoding.ts";
import { FileStore } from "../src/file-store.ts";
import { verifyLicenseKey } from "../src/license.ts";
import { loadNodeEnv } from "../src/node-server.ts";
import { MemoryStore, kvStore, type KVNamespaceLike } from "../src/store.ts";
import { stripeSignatureHeader } from "../src/stripe.ts";
import worker from "../src/worker.ts";
import { TEST_PUBLIC_KEY, TEST_SEED, WEBHOOK_SECRET, stripeEvent, succeededPaymentIntent, testEnv } from "./support/helpers.ts";

const temp = await mkdtemp(path.join(tmpdir(), "waxseal-service-test-"));
after(() => rm(temp, { recursive: true, force: true }));

class FakeKv implements KVNamespaceLike {
  readonly data = new Map<string, string>();
  readonly puts: Array<{ key: string; options: { expirationTtl?: number } | undefined }> = [];
  async get(key: string): Promise<string | null> {
    return this.data.get(key) ?? null;
  }
  async put(key: string, value: string, options?: { expirationTtl?: number }): Promise<void> {
    this.puts.push({ key, options });
    this.data.set(key, value);
  }
}

describe("stores", () => {
  it("MemoryStore expires keys", async () => {
    let now = 0;
    const store = new MemoryStore(() => now);
    await store.put("a", "1", { ttlSeconds: 10 });
    await store.put("b", "2");
    assert.equal(await store.get("a"), "1");
    now = 10_000;
    assert.equal(await store.get("a"), null);
    assert.equal(await store.get("b"), "2");
  });

  it("kvStore maps ttlSeconds to expirationTtl with Cloudflare's 60 s minimum", async () => {
    const kv = new FakeKv();
    const store = kvStore(kv);
    await store.put("x", "1", { ttlSeconds: 7200 });
    await store.put("y", "1", { ttlSeconds: 5 });
    await store.put("z", "1");
    assert.deepEqual(kv.puts.map((p) => p.options), [{ expirationTtl: 7200 }, { expirationTtl: 60 }, undefined]);
    assert.equal(await store.get("x"), "1");
  });

  it("FileStore persists across instances, expires keys and keeps the file private", async () => {
    const file = path.join(temp, "data", "store.json");
    let now = 1_000_000;
    const first = new FileStore(file, () => now);
    await first.put("license", "kept");
    await first.put("counter", "1", { ttlSeconds: 60 });
    const second = new FileStore(file, () => now);
    assert.equal(await second.get("license"), "kept");
    assert.equal(await second.get("counter"), "1");
    now += 61_000;
    assert.equal(await second.get("counter"), null);
    assert.equal((await stat(file)).mode & 0o777, 0o600);
    assert.ok(JSON.parse(await readFile(file, "utf8")).license);
  });

  it("FileStore serializes concurrent writes", async () => {
    const file = path.join(temp, "concurrent.json");
    const store = new FileStore(file);
    await Promise.all(Array.from({ length: 25 }, (_, i) => store.put(`k${i}`, String(i))));
    const reread = new FileStore(file);
    for (let i = 0; i < 25; i++) assert.equal(await reread.get(`k${i}`), String(i));
  });
});

describe("config", () => {
  it("uses the spec defaults", () => {
    const config = loadConfig({});
    assert.equal(config.stripeApiBase, "https://api.stripe.com");
    assert.equal(config.priceCents, 7900);
    assert.equal(config.regularPriceCents, 9900);
    assert.equal(config.launchPricing, true);
    assert.equal(config.currency, "usd");
    assert.equal(config.emailProvider, "log");
    assert.equal(config.testMode, true);
    assert.equal(config.allowedOrigins.size, 0);
  });

  it("normalizes origins and flags bad values by name only", () => {
    const config = loadConfig(
      testEnv({
        ALLOWED_ORIGINS: " https://Waxseal.Example/ , http://localhost:4200,,",
        CURRENCY: "USD",
        STRIPE_WEBHOOK_SECRET: "not-a-whsec",
        LICENSE_SIGNING_KEY: "short",
      }),
    );
    assert.deepEqual([...config.allowedOrigins], ["https://waxseal.example", "http://localhost:4200"]);
    assert.equal(config.currency, "usd");
    assert.ok(config.problems.has("STRIPE_WEBHOOK_SECRET"));
    assert.ok(config.problems.has("LICENSE_SIGNING_KEY"));
    assert.ok(![...config.problems.values()].some((problem) => problem.includes("short")));
  });

  it("requires SITE_URL and https in live mode", () => {
    const live = loadConfig({ STRIPE_SECRET_KEY: "sk_live_x", STRIPE_API_BASE: "http://localhost:4210" });
    assert.equal(live.testMode, false);
    assert.ok(live.problems.has("SITE_URL"));
    assert.ok(live.problems.has("STRIPE_API_BASE"));
    assert.equal(loadConfig({ STRIPE_SECRET_KEY: "rk_live_x" }).testMode, false, "restricted keys count");
  });
});

describe("loadNodeEnv", () => {
  it("reads .env.local, lets the process env override it and loads LICENSE_SIGNING_KEY_FILE", async () => {
    const dir = await mkdtemp(path.join(temp, "env-"));
    await writeFile(path.join(dir, "seed.txt"), `${TEST_SEED}\n`);
    await writeFile(
      path.join(dir, ".env.local"),
      ["# comment", "STRIPE_SECRET_KEY=sk_test_from_file", "CURRENCY=usd", "LICENSE_SIGNING_KEY_FILE=seed.txt", ""].join("\n"),
    );
    const { env, notes } = await loadNodeEnv({ baseDir: dir, processEnv: { CURRENCY: "eur", PATH: "/bin" } });
    assert.equal(env.STRIPE_SECRET_KEY, "sk_test_from_file");
    assert.equal(env.CURRENCY, "eur");
    assert.equal(env.LICENSE_SIGNING_KEY, TEST_SEED);
    assert.equal(env.ALLOWED_ORIGINS, "http://localhost:4200,http://127.0.0.1:4200");
    assert.equal((env as Record<string, unknown>).PATH, undefined, "only known variables reach the handler");
    assert.ok(!notes.join(" ").includes(TEST_SEED), "never echoes the seed");
  });

  it("fails clearly, without contents, when the key file is missing", async () => {
    await assert.rejects(
      loadNodeEnv({ envFile: null, processEnv: { LICENSE_SIGNING_KEY_FILE: path.join(temp, "missing.seed") } }),
      /LICENSE_SIGNING_KEY_FILE: cannot read .*missing\.seed \(ENOENT\)/,
    );
  });

  it("does not default CORS origins for live keys", async () => {
    const { env } = await loadNodeEnv({ envFile: null, processEnv: { STRIPE_SECRET_KEY: "sk_live_x" } });
    assert.equal(env.ALLOWED_ORIGINS, undefined);
  });
});

describe("Cloudflare Worker entry", () => {
  it("serves the API with the LICENSES KV binding, waitUntil and CF-Connecting-IP", async () => {
    const kv = new FakeKv();
    const waited: Promise<unknown>[] = [];
    const ctx = { waitUntil: (promise: Promise<unknown>) => void waited.push(promise) };
    const env = { ...testEnv(), LICENSES: kv };

    const health = await worker.fetch(new Request("https://license.waxseal.example/api/health"), env, ctx);
    assert.deepEqual(await health.json(), { ok: true });

    const paymentIntent = succeededPaymentIntent({ created: Math.floor(Date.now() / 1000) });
    const body = JSON.stringify(stripeEvent("payment_intent.succeeded", paymentIntent));
    const signature = await stripeSignatureHeader(WEBHOOK_SECRET, utf8Encode(body), Math.floor(Date.now() / 1000));
    const originalLog = console.log;
    console.log = () => {};
    try {
      const response = await worker.fetch(
        new Request("https://license.waxseal.example/api/stripe/webhook", {
          method: "POST",
          headers: { "Stripe-Signature": signature },
          body,
        }),
        env,
        ctx,
      );
      assert.equal(response.status, 200);
      const record = JSON.parse(kv.data.get(`pi:${paymentIntent.id}`)!);
      assert.ok((await verifyLicenseKey(record.licenseKey, TEST_PUBLIC_KEY)).ok);

      const recover = await worker.fetch(
        new Request("https://license.waxseal.example/api/recover", {
          method: "POST",
          headers: { "Content-Type": "application/json", "CF-Connecting-IP": "203.0.113.50" },
          body: JSON.stringify({ email: "jane@example.com" }),
        }),
        env,
        ctx,
      );
      assert.equal(recover.status, 200);
      assert.equal(waited.length, 1, "recovery work handed to ctx.waitUntil");
      await Promise.all(waited);
      assert.ok([...kv.data.keys()].some((key) => key.startsWith("rl:recover-ip:")), "IP rate limit applied");
      const rateLimitPut = kv.puts.find((put) => put.key.startsWith("rl:"));
      assert.deepEqual(rateLimitPut?.options, { expirationTtl: 7200 });
    } finally {
      console.log = originalLog;
    }
  });
});
