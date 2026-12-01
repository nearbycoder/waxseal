/** The browser-facing endpoints, in-process against FakeStripe (no network). */
import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { sha256Hex } from "../src/encoding.ts";
import { getLicenseRecord } from "../src/fulfillment.ts";
import { PAYMENT_DESCRIPTION } from "../src/handler.ts";
import { verifyLicenseKey } from "../src/license.ts";
import { MemoryStore } from "../src/store.ts";
import { StripeApiError } from "../src/stripe.ts";
import {
  API,
  SITE_ORIGIN,
  TEST_PUBLIC_KEY,
  harness,
  json,
  licenseQuery,
  stripeEvent,
  succeededPaymentIntent,
  type Harness,
} from "./support/helpers.ts";

const HOUR = 3600 * 1000;

async function buy(h: Harness, email = "Ada@Example.com", name = "Ada Lovelace") {
  const response = await h.post("/api/checkout", { email, name, idempotencyKey: crypto.randomUUID() });
  assert.equal(response.status, 200);
  const body = await json(response);
  const paymentIntent = h.stripe.succeed(body.paymentIntentId as string);
  await h.webhook(stripeEvent("payment_intent.succeeded", paymentIntent));
  return paymentIntent;
}

describe("GET /api/health and /api/config", () => {
  it("reports health", async () => {
    const response = await harness().get("/api/health");
    assert.equal(response.status, 200);
    assert.deepEqual(await json(response), { ok: true });
    assert.equal(response.headers.get("Cache-Control"), "no-store");
  });

  it("returns the public checkout configuration with launch pricing", async () => {
    const response = await harness().get("/api/config");
    assert.equal(response.status, 200);
    assert.deepEqual(await json(response), {
      publishableKey: "pk_test_unit",
      currency: "usd",
      priceCents: 7900,
      regularPriceCents: 9900,
      launchPricing: true,
      testMode: true,
      productName: "Waxseal",
    });
  });

  it("charges the regular price when launch pricing is off", async () => {
    const h = harness({ env: { LAUNCH_PRICING: "false" } });
    const config = await json(await h.get("/api/config"));
    assert.equal(config.priceCents, 9900);
    assert.equal(config.launchPricing, false);
    const checkout = await json(await h.post("/api/checkout", { email: "a@example.com" }));
    assert.equal(checkout.amount, 9900);
  });

  it("reports live mode from live keys", async () => {
    const h = harness({ env: { STRIPE_SECRET_KEY: "sk_live_x", STRIPE_PUBLISHABLE_KEY: "pk_live_x" } });
    assert.equal((await json(await h.get("/api/config"))).testMode, false);
  });

  it("answers 503 (without naming secrets) when keys are missing or from different modes", async () => {
    for (const env of [{ STRIPE_PUBLISHABLE_KEY: "" }, { STRIPE_SECRET_KEY: "sk_live_x" }, { PRICE_CENTS: "79.00" }]) {
      const response = await harness({ env }).get("/api/config");
      assert.equal(response.status, 503, JSON.stringify(env));
      assert.deepEqual(await json(response), {
        error: "not_configured",
        message: "The license service is not fully configured yet.",
      });
    }
  });
});

describe("POST /api/checkout", () => {
  it("creates a PaymentIntent with the server-side price and buyer details", async () => {
    const h = harness();
    const response = await h.post("/api/checkout", { email: "  Ada@Example.COM ", name: "  Ada ‮ecalevol‬  Lovelace " });
    assert.equal(response.status, 200);
    const body = await json(response);
    assert.match(body.clientSecret as string, /^pi_\w+_secret_\w+$/);
    assert.match(body.paymentIntentId as string, /^pi_/);
    assert.equal(body.amount, 7900);
    assert.equal(body.currency, "usd");
    assert.equal(response.headers.get("Access-Control-Allow-Origin"), SITE_ORIGIN);

    assert.equal(h.stripe.createCalls.length, 1);
    const call = h.stripe.createCalls[0]!;
    assert.deepEqual(call, {
      amount: 7900,
      currency: "usd",
      receiptEmail: "ada@example.com",
      description: PAYMENT_DESCRIPTION,
      metadata: { product: "waxseal", email: "ada@example.com", name: "Ada ecalevol Lovelace" },
      idempotencyKey: undefined,
    });
  });

  it("ignores any amount the client sends", async () => {
    const h = harness();
    await h.post("/api/checkout", { email: "a@example.com", amount: 1, priceCents: 1, currency: "jpy" });
    assert.equal(h.stripe.createCalls[0]!.amount, 7900);
    assert.equal(h.stripe.createCalls[0]!.currency, "usd");
  });

  it("omits an empty name from metadata", async () => {
    const h = harness();
    await h.post("/api/checkout", { email: "a@example.com", name: "   " });
    assert.deepEqual(h.stripe.createCalls[0]!.metadata, { product: "waxseal", email: "a@example.com" });
  });

  it("passes an Idempotency-Key bound to the client key and purchase details", async () => {
    const h = harness();
    const key = crypto.randomUUID();
    const first = await json(await h.post("/api/checkout", { email: "a@example.com", idempotencyKey: key }));
    const retry = await json(await h.post("/api/checkout", { email: "a@example.com", idempotencyKey: key }));
    assert.equal(retry.paymentIntentId, first.paymentIntentId, "a retry returns the same PaymentIntent");
    const changed = await json(await h.post("/api/checkout", { email: "b@example.com", idempotencyKey: key }));
    assert.notEqual(changed.paymentIntentId, first.paymentIntentId, "a changed email gets a new PaymentIntent");

    const sent = h.stripe.createCalls.map((call) => call.idempotencyKey);
    const expected = `waxseal-checkout-${await sha256Hex([key, "a@example.com", "", 7900, "usd"].join("\n"))}`;
    assert.equal(sent[0], expected);
    assert.equal(sent[1], expected);
    assert.notEqual(sent[2], expected);
    assert.ok(sent[0]!.length <= 255);
  });

  it("validates input", async () => {
    const h = harness();
    const cases: Array<[unknown, number, string]> = [
      [{}, 400, "invalid_email"],
      [{ email: "not-an-email" }, 400, "invalid_email"],
      [{ email: "a@b" }, 400, "invalid_email"],
      [{ email: "a b@example.com" }, 400, "invalid_email"],
      [{ email: `${"x".repeat(250)}@example.com` }, 400, "invalid_email"],
      [{ email: 42 }, 400, "invalid_email"],
      [{ email: "a@example.com", name: "x".repeat(81) }, 400, "invalid_name"],
      [{ email: "a@example.com", name: 7 }, 400, "invalid_name"],
      [{ email: "a@example.com", idempotencyKey: "has space" }, 400, "invalid_idempotency_key"],
      [{ email: "a@example.com", idempotencyKey: "k".repeat(256) }, 400, "invalid_idempotency_key"],
      [[1, 2], 400, "invalid_json"],
      ["{not json", 400, "invalid_json"],
    ];
    for (const [body, status, error] of cases) {
      const response = await h.post("/api/checkout", body);
      assert.equal(response.status, status, JSON.stringify(body).slice(0, 60));
      assert.equal((await json(response)).error, error);
    }
    const okAt80 = await h.post("/api/checkout", { email: "a@example.com", name: "é".repeat(80) });
    assert.equal(okAt80.status, 200);
    assert.equal(h.stripe.createCalls.length, 1);
  });

  it("requires JSON, limits body size and method", async () => {
    const h = harness();
    const form = await h.post("/api/checkout", "email=a@example.com", { headers: { "Content-Type": "application/x-www-form-urlencoded" } });
    assert.equal(form.status, 415);
    const big = await h.post("/api/checkout", { email: "a@example.com", name: "x".repeat(9000) });
    assert.equal(big.status, 413);
    const get = await h.get("/api/checkout");
    assert.equal(get.status, 405);
    assert.equal(get.headers.get("Allow"), "POST, OPTIONS");
    assert.equal(h.stripe.createCalls.length, 0);
  });

  it("maps Stripe failures to 502 without leaking details", async () => {
    const h = harness();
    h.stripe.failWith = new StripeApiError(401, "Invalid API Key provided: sk_test_****unit", "invalid_request_error");
    const response = await h.post("/api/checkout", { email: "a@example.com" });
    assert.equal(response.status, 502);
    const body = await json(response);
    assert.equal(body.error, "payment_provider_error");
    assert.ok(!JSON.stringify(body).includes("sk_test"));
    assert.equal(response.headers.get("Access-Control-Allow-Origin"), SITE_ORIGIN, "CORS headers on errors too");
  });
});

describe("GET /api/license", () => {
  it("is pending until the payment succeeds", async () => {
    const h = harness();
    const checkout = await json(await h.post("/api/checkout", { email: "ada@example.com" }));
    const paymentIntent = h.stripe.intents.get(checkout.paymentIntentId as string)!;
    const response = await h.get(licenseQuery(paymentIntent));
    assert.equal(response.status, 200);
    assert.deepEqual(await json(response), { status: "pending" });

    paymentIntent.status = "processing";
    assert.deepEqual(await json(await h.get(licenseQuery(paymentIntent))), { status: "pending" });
  });

  it("is ready with the same key the webhook emailed", async () => {
    const h = harness();
    const paymentIntent = await buy(h);
    const response = await h.get(licenseQuery(paymentIntent));
    assert.equal(response.status, 200);
    const body = await json(response);
    const record = await getLicenseRecord(h.store, paymentIntent.id);
    assert.deepEqual(body, {
      status: "ready",
      licenseKey: record!.licenseKey,
      activationUrl: `waxseal://activate?key=${encodeURIComponent(record!.licenseKey)}`,
      email: "ada@example.com",
    });
    assert.ok(h.email.sent[0]!.text.includes(record!.licenseKey));
  });

  it("issues on demand when the webhook has not arrived, without emailing; the webhook emails once later", async () => {
    const h = harness();
    const checkout = await json(await h.post("/api/checkout", { email: "ada@example.com", name: "Ada" }));
    const paymentIntent = h.stripe.succeed(checkout.paymentIntentId as string);

    const first = await json(await h.get(licenseQuery(paymentIntent)));
    assert.equal(first.status, "ready");
    assert.ok((await verifyLicenseKey(first.licenseKey as string, TEST_PUBLIC_KEY)).ok);
    assert.equal(h.email.sent.length, 0, "the success page path does not send email");
    assert.equal((await getLicenseRecord(h.store, paymentIntent.id))!.issuedVia, "license_endpoint");

    const second = await json(await h.get(licenseQuery(paymentIntent)));
    assert.equal(second.licenseKey, first.licenseKey);

    await h.webhook(stripeEvent("payment_intent.succeeded", paymentIntent));
    await h.webhook(stripeEvent("payment_intent.succeeded", paymentIntent));
    assert.equal(h.email.sent.length, 1);
    assert.ok(h.email.sent[0]!.text.includes(first.licenseKey as string));
  });

  it("answers 403 for the wrong client secret and 404 for unknown or foreign payments", async () => {
    const h = harness();
    const paymentIntent = await buy(h);
    const wrong = await h.get(licenseQuery({ id: paymentIntent.id, client_secret: `${paymentIntent.id}_secret_wrong` }));
    assert.equal(wrong.status, 403);
    assert.equal((await json(wrong)).error, "forbidden");
    assert.ok(!JSON.stringify(await json(await h.get(licenseQuery({ id: paymentIntent.id, client_secret: `${paymentIntent.id}_secret_x` })))).includes("WAX1-"));

    const unknown = await h.get(licenseQuery({ id: "pi_doesnotexist", client_secret: "pi_doesnotexist_secret_x" }));
    assert.equal(unknown.status, 404);

    const foreign = h.stripe.put(succeededPaymentIntent({ metadata: { product: "something-else", email: "x@example.com" } }));
    assert.equal((await h.get(licenseQuery(foreign))).status, 404);
  });

  it("validates its query parameters", async () => {
    const h = harness();
    for (const query of ["", "?payment_intent=pi_123", "?client_secret=pi_1_secret_2", "?payment_intent=nope&client_secret=pi_1_secret_2"]) {
      const response = await h.get(`/api/license${query}`);
      assert.equal(response.status, 400, query);
    }
    assert.equal(h.stripe.retrieveCalls.length, 0);
  });

  it("answers 422 for a succeeded payment that does not match the price", async () => {
    const h = harness();
    const cheap = h.stripe.put(succeededPaymentIntent({ amount: 500, amount_received: 500 }));
    const response = await h.get(licenseQuery(cheap));
    assert.equal(response.status, 422);
    assert.equal((await json(response)).error, "payment_mismatch");
    assert.equal(await getLicenseRecord(h.store, cheap.id), null);
  });

  it("answers 502 when Stripe cannot be reached", async () => {
    const h = harness();
    h.stripe.failWith = new StripeApiError(0, "could not reach Stripe", "api_connection_error");
    const response = await h.get(licenseQuery({ id: "pi_123", client_secret: "pi_123_secret_456" }));
    assert.equal(response.status, 502);
  });
});

describe("POST /api/recover", () => {
  it("re-sends every license bought with the address, and only to that address", async () => {
    const h = harness();
    const first = await buy(h, "ada@example.com");
    const second = await buy(h, "ADA@example.com ");
    await buy(h, "someone@example.com");
    h.email.sent.length = 0;

    const response = await h.post("/api/recover", { email: " Ada@Example.com" });
    assert.equal(response.status, 200);
    assert.deepEqual(await json(response), { ok: true });
    await h.settle();
    assert.equal(h.email.sent.length, 1);
    const message = h.email.sent[0]!;
    assert.equal(message.to, "ada@example.com");
    assert.equal(message.subject, "Your Waxseal license keys");
    for (const paymentIntent of [first, second]) {
      const record = await getLicenseRecord(h.store, paymentIntent.id);
      assert.ok(message.text.includes(record!.licenseKey));
      assert.ok(message.text.includes(`waxseal://activate?key=${record!.licenseKey}`));
    }
  });

  it("answers identically whether or not licenses exist (no enumeration)", async () => {
    const h = harness();
    await buy(h, "known@example.com");
    h.email.sent.length = 0;
    const known = await h.post("/api/recover", { email: "known@example.com" });
    const unknown = await h.post("/api/recover", { email: "unknown@example.com" });
    assert.equal(known.status, unknown.status);
    assert.deepEqual([...known.headers], [...unknown.headers]);
    assert.equal(await known.text(), await unknown.text());
    await h.settle();
    assert.deepEqual(h.email.sent.map((message) => message.to), ["known@example.com"]);
  });

  it("does the lookup after responding when the host supports waitUntil", async () => {
    const h = harness();
    await buy(h, "known@example.com");
    h.email.sent.length = 0;
    await h.post("/api/recover", { email: "known@example.com" });
    assert.equal(h.email.sent.length, 0, "nothing sent before the background work runs");
    await h.settle();
    assert.equal(h.email.sent.length, 1);
  });

  it("limits each address to 3 emails per hour", async () => {
    const h = harness();
    await buy(h, "ada@example.com");
    h.email.sent.length = 0;
    for (let i = 0; i < 5; i++) {
      const response = await h.post("/api/recover", { email: "ada@example.com" }, { headers: {} });
      assert.deepEqual(await json(response), { ok: true });
    }
    await h.settle();
    assert.equal(h.email.sent.length, 3);

    h.clock.now += HOUR;
    await h.post("/api/recover", { email: "ada@example.com" });
    await h.settle();
    assert.equal(h.email.sent.length, 4, "allowed again in the next hour");
  });

  it("limits each IP to 10 requests per hour", async () => {
    const h = harness();
    const addresses = Array.from({ length: 12 }, (_, i) => `buyer${i}@example.com`);
    for (const address of addresses) await buy(h, address);
    h.email.sent.length = 0;
    for (const address of addresses) await h.post("/api/recover", { email: address });
    await h.settle();
    assert.equal(h.email.sent.length, 10);

    const otherIp = await h.call(
      new Request(`${API}/api/recover`, {
        method: "POST",
        headers: { "Content-Type": "application/json", Origin: SITE_ORIGIN },
        body: JSON.stringify({ email: addresses[11] }),
      }),
      { clientIp: "198.51.100.9" },
    );
    assert.equal(otherIp.status, 200);
    await h.settle();
    assert.equal(h.email.sent.length, 11, "another IP is not affected");
  });

  it("does not re-send fully refunded licenses", async () => {
    const h = harness();
    const refunded = await buy(h, "ada@example.com");
    const kept = await buy(h, "ada@example.com");
    await h.webhook(
      stripeEvent("charge.refunded", {
        id: "ch_r",
        object: "charge",
        amount: 7900,
        amount_refunded: 7900,
        refunded: true,
        currency: "usd",
        payment_intent: refunded.id,
      }),
    );
    h.email.sent.length = 0;
    await h.post("/api/recover", { email: "ada@example.com" });
    await h.settle();
    assert.equal(h.email.sent.length, 1);
    assert.equal(h.email.sent[0]!.subject, "Your Waxseal license key");
    assert.ok(h.email.sent[0]!.text.includes((await getLicenseRecord(h.store, kept.id))!.licenseKey));
    assert.ok(!h.email.sent[0]!.text.includes((await getLicenseRecord(h.store, refunded.id))!.licenseKey));
  });

  it("rejects invalid email with 400 and still answers ok when sending fails", async () => {
    const h = harness();
    assert.equal((await h.post("/api/recover", { email: "nope" })).status, 400);
    await buy(h, "ada@example.com");
    h.email.failures = 5;
    const response = await h.post("/api/recover", { email: "ada@example.com" });
    assert.deepEqual(await json(response), { ok: true });
    await h.settle();
    assert.ok(h.log.lines.some((line) => line.message === "license recovery failed"));
  });

  it("awaits the work inline when the host has no waitUntil", async () => {
    const h = harness();
    await buy(h, "ada@example.com");
    h.email.sent.length = 0;
    const inline = await h.call(
      new Request(`${API}/api/recover`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ email: "ada@example.com" }),
      }),
      { waitUntil: undefined },
    );
    assert.equal(inline.status, 200);
    assert.equal(h.email.sent.length, 1, "sent before the response resolved");
  });
});

describe("CORS", () => {
  it("echoes allowed origins and varies on Origin", async () => {
    const h = harness();
    for (const origin of [SITE_ORIGIN, "http://localhost:4200"]) {
      const response = await h.get("/api/config", origin);
      assert.equal(response.status, 200);
      assert.equal(response.headers.get("Access-Control-Allow-Origin"), origin);
      assert.equal(response.headers.get("Vary"), "Origin");
    }
  });

  it("refuses other origins with 403 and no CORS headers", async () => {
    const h = harness();
    for (const origin of ["https://evil.example", "https://waxseal.example.evil.example", "null", "http://localhost:4201"]) {
      const response = await h.post("/api/checkout", { email: "a@example.com" }, { origin });
      assert.equal(response.status, 403, origin);
      assert.equal(response.headers.get("Access-Control-Allow-Origin"), null);
      assert.equal((await json(response)).error, "origin_not_allowed");
    }
    assert.equal(h.stripe.createCalls.length, 0);
  });

  it("answers preflight for allowed origins only", async () => {
    const h = harness();
    const preflight = (origin: string) =>
      h.call(
        new Request(`${API}/api/checkout`, {
          method: "OPTIONS",
          headers: { Origin: origin, "Access-Control-Request-Method": "POST", "Access-Control-Request-Headers": "content-type" },
        }),
      );
    const ok = await preflight(SITE_ORIGIN);
    assert.equal(ok.status, 204);
    assert.equal(ok.headers.get("Access-Control-Allow-Origin"), SITE_ORIGIN);
    assert.equal(ok.headers.get("Access-Control-Allow-Methods"), "POST, OPTIONS");
    assert.equal(ok.headers.get("Access-Control-Allow-Headers"), "Content-Type");
    assert.equal(ok.headers.get("Access-Control-Max-Age"), "600");
    const denied = await preflight("https://evil.example");
    assert.equal(denied.status, 403);
    assert.equal(denied.headers.get("Access-Control-Allow-Origin"), null);
  });

  it("serves requests without an Origin (curl, servers) without CORS headers", async () => {
    const response = await harness().get("/api/health", null);
    assert.equal(response.status, 200);
    assert.equal(response.headers.get("Access-Control-Allow-Origin"), null);
  });

  it("allows no browser origin when ALLOWED_ORIGINS is empty", async () => {
    const response = await harness({ env: { ALLOWED_ORIGINS: "" } }).get("/api/config", SITE_ORIGIN);
    assert.equal(response.status, 403);
  });
});

describe("routing and failures", () => {
  it("answers 404 JSON for unknown paths and tolerates a trailing slash", async () => {
    const h = harness();
    const missing = await h.get("/api/nope");
    assert.equal(missing.status, 404);
    assert.equal((await json(missing)).error, "not_found");
    assert.equal((await h.get("/")).status, 404);
    assert.equal((await h.get("/api/health/")).status, 200);
  });

  it("turns unexpected errors into a generic 500", async () => {
    const h = harness();
    const broken = new MemoryStore();
    broken.get = async () => {
      throw new Error("storage exploded: secret detail");
    };
    const response = await h.call(
      new Request(`${API}/api/stripe/webhook`, { method: "POST", body: "{}", headers: { "Stripe-Signature": "t=1,v1=00" } }),
      { store: broken },
    );
    assert.equal(response.status, 400, "signature is checked before storage is touched");

    const paymentIntent = succeededPaymentIntent();
    h.stripe.put(paymentIntent);
    const failure = await h.call(new Request(`${API}${licenseQuery(paymentIntent)}`), { store: broken });
    assert.equal(failure.status, 500);
    const body = await json(failure);
    assert.equal(body.error, "internal_error");
    assert.ok(!JSON.stringify(body).includes("secret detail"));
  });

  it("answers 503 when there is no storage", async () => {
    const h = harness();
    const response = await h.call(new Request(`${API}/api/recover`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ email: "a@example.com" }),
    }), { store: undefined });
    assert.equal(response.status, 503);
  });
});
