/**
 * Integration tests against stripe-mock (http://localhost:4210), which validates every request
 * against Stripe's OpenAPI spec: an unknown or mistyped parameter fails these tests.
 *
 * stripe-mock is started here if it is not already running, and stopped afterwards if it was
 * started here. If it is not installed the suite is skipped (set REQUIRE_STRIPE_MOCK=1 to fail
 * instead). Where PaymentIntent state matters, the last test layers createStripeMockOverlay on
 * top: requests still go to stripe-mock, then the overlay supplies status/metadata/secret.
 */
import assert from "node:assert/strict";
import { after, before, describe, it, type TestContext } from "node:test";
import { utf8Encode } from "../src/encoding.ts";
import { handle, PAYMENT_DESCRIPTION } from "../src/handler.ts";
import { verifyLicenseKey } from "../src/license.ts";
import { MemoryStore } from "../src/store.ts";
import { StripeApiError, createStripeRestClient, stripeSignatureHeader, type FetchFn } from "../src/stripe.ts";
import {
  API,
  CapturingEmail,
  SITE_ORIGIN,
  TEST_PUBLIC_KEY,
  WEBHOOK_SECRET,
  capturingLogger,
  json,
  licenseQuery,
  stripeEvent,
  testEnv,
} from "./support/helpers.ts";
import { createStripeMockOverlay } from "./support/stripe-mock-overlay.ts";
import { STRIPE_MOCK_URL, StripeMockUnavailable, ensureStripeMock, type StripeMockHandle } from "./support/stripe-mock.ts";

let mock: StripeMockHandle | undefined;
let skipReason: string | undefined;

before(async () => {
  try {
    mock = await ensureStripeMock();
  } catch (error) {
    if (error instanceof StripeMockUnavailable && !process.env.REQUIRE_STRIPE_MOCK) skipReason = error.message;
    else throw error;
  }
});

after(async () => {
  await mock?.stop();
});

function skipIfUnavailable(t: TestContext): boolean {
  if (skipReason) t.skip(skipReason);
  return Boolean(skipReason);
}

interface Recorded {
  url: string;
  method: string;
  headers: Headers;
  body: string;
  status: number;
}

/** Real fetch to stripe-mock, recording each request. */
function recordingFetch(): { fetchFn: FetchFn; requests: Recorded[] } {
  const requests: Recorded[] = [];
  const fetchFn: FetchFn = async (input, init) => {
    const request = new Request(input, init);
    const body = request.method === "POST" ? await request.clone().text() : "";
    const response = await fetch(request);
    requests.push({ url: request.url, method: request.method, headers: request.headers, body, status: response.status });
    return response;
  };
  return { fetchFn, requests };
}

const env = () => testEnv({ STRIPE_SECRET_KEY: "sk_test_stripemock", STRIPE_API_BASE: STRIPE_MOCK_URL });

describe("stripe-mock", () => {
  it("accepts the exact PaymentIntent create request the client sends", async (t) => {
    if (skipIfUnavailable(t)) return;
    const client = createStripeRestClient({ secretKey: "sk_test_stripemock", apiBase: STRIPE_MOCK_URL });
    const paymentIntent = await client.createPaymentIntent({
      amount: 7900,
      currency: "usd",
      receiptEmail: "jane@example.com",
      description: PAYMENT_DESCRIPTION,
      metadata: { product: "waxseal", email: "jane@example.com", name: "Jane Doe" },
      idempotencyKey: `waxseal-checkout-${crypto.randomUUID()}`,
    });
    assert.match(paymentIntent.id, /^pi_/);
    assert.match(paymentIntent.client_secret ?? "", /_secret_/);
    // stripe-mock reflects these request parameters into its response.
    assert.equal(paymentIntent.amount, 7900);
    assert.equal(paymentIntent.currency, "usd");
    assert.equal(paymentIntent.receipt_email, "jane@example.com");
  });

  it("POST /api/checkout sends a valid form-encoded request with an Idempotency-Key", async (t) => {
    if (skipIfUnavailable(t)) return;
    const { fetchFn, requests } = recordingFetch();
    const response = await handle(
      new Request(`${API}/api/checkout`, {
        method: "POST",
        headers: { "Content-Type": "application/json", Origin: SITE_ORIGIN },
        body: JSON.stringify({ email: "Jane@Example.com", name: "Jane Doe", idempotencyKey: "0d6c7a4e-0f43-4d4b-9b7c-5c3c8e9f2a11" }),
      }),
      env(),
      { fetch: fetchFn, store: new MemoryStore(), log: capturingLogger() },
    );
    assert.equal(response.status, 200);
    const body = await json(response);
    assert.match(body.paymentIntentId as string, /^pi_/);
    assert.match(body.clientSecret as string, /^pi_\w+_secret_\w+$/);
    assert.equal(body.amount, 7900);
    assert.equal(body.currency, "usd");

    assert.equal(requests.length, 1);
    const [sent] = requests;
    assert.equal(sent!.status, 200);
    assert.equal(sent!.method, "POST");
    assert.equal(new URL(sent!.url).pathname, "/v1/payment_intents");
    assert.equal(sent!.headers.get("Authorization"), "Bearer sk_test_stripemock");
    assert.equal(sent!.headers.get("Content-Type"), "application/x-www-form-urlencoded");
    assert.match(sent!.headers.get("Idempotency-Key") ?? "", /^waxseal-checkout-[0-9a-f]{64}$/);
    assert.deepEqual(Object.fromEntries(new URLSearchParams(sent!.body)), {
      amount: "7900",
      currency: "usd",
      "automatic_payment_methods[enabled]": "true",
      receipt_email: "jane@example.com",
      description: PAYMENT_DESCRIPTION,
      "metadata[product]": "waxseal",
      "metadata[email]": "jane@example.com",
      "metadata[name]": "Jane Doe",
    });
  });

  it("retrieves a PaymentIntent by id", async (t) => {
    if (skipIfUnavailable(t)) return;
    const client = createStripeRestClient({ secretKey: "sk_test_stripemock", apiBase: STRIPE_MOCK_URL });
    const paymentIntent = await client.retrievePaymentIntent("pi_3WaxsealTest0000000000");
    assert.equal(paymentIntent?.id, "pi_3WaxsealTest0000000000");
    assert.equal(paymentIntent?.object, "payment_intent");
  });

  it("surfaces Stripe's error shape as StripeApiError", async (t) => {
    if (skipIfUnavailable(t)) return;
    const client = createStripeRestClient({ secretKey: "sk_test_stripemock", apiBase: STRIPE_MOCK_URL });
    await assert.rejects(client.request("POST", "/v1/payment_intents", { amount: 7900, currency: "usd", not_a_param: 1 }), (error) => {
      assert.ok(error instanceof StripeApiError);
      assert.equal(error.status, 400);
      assert.equal(error.type, "invalid_request_error");
      return true;
    });
    const unauthenticated = createStripeRestClient({ secretKey: "not-a-key", apiBase: STRIPE_MOCK_URL });
    await assert.rejects(unauthenticated.retrievePaymentIntent("pi_123"), (error) => {
      assert.ok(error instanceof StripeApiError);
      assert.equal(error.status, 401);
      return true;
    });
  });

  it("GET /api/license: a secret that does not match the PaymentIntent is 403", async (t) => {
    if (skipIfUnavailable(t)) return;
    const response = await handle(
      new Request(`${API}${licenseQuery({ id: "pi_3WaxsealTest0000000000", client_secret: "pi_3WaxsealTest0000000000_secret_guess" })}`),
      env(),
      { store: new MemoryStore(), log: capturingLogger() },
    );
    assert.equal(response.status, 403);
  });

  it("GET /api/license: a PaymentIntent without Waxseal metadata is 404 even with its own secret", async (t) => {
    if (skipIfUnavailable(t)) return;
    // stripe-mock's fixture carries no metadata; use its own client_secret to get past the 403.
    const client = createStripeRestClient({ secretKey: "sk_test_stripemock", apiBase: STRIPE_MOCK_URL });
    const fixture = await client.retrievePaymentIntent("pi_3WaxsealTest0000000000");
    const response = await handle(
      new Request(`${API}${licenseQuery({ id: "pi_3WaxsealTest0000000000", client_secret: fixture!.client_secret! })}`),
      env(),
      { store: new MemoryStore(), log: capturingLogger() },
    );
    assert.equal(response.status, 404);
  });

  it("full purchase: checkout → payment → signed webhook → license (stripe-mock + state overlay)", async (t) => {
    if (skipIfUnavailable(t)) return;
    const overlay = createStripeMockOverlay();
    const email = new CapturingEmail();
    const deps = { fetch: overlay.fetch, store: new MemoryStore(), email, log: capturingLogger() };
    const call = (request: Request) => handle(request, env(), deps);

    const checkout = await json(
      await call(
        new Request(`${API}/api/checkout`, {
          method: "POST",
          headers: { "Content-Type": "application/json", Origin: SITE_ORIGIN },
          body: JSON.stringify({ email: "jane@example.com", name: "Jane Doe" }),
        }),
      ),
    );
    const id = checkout.paymentIntentId as string;
    const secret = checkout.clientSecret as string;
    const pending = await json(await call(new Request(`${API}${licenseQuery({ id, client_secret: secret })}`)));
    assert.deepEqual(pending, { status: "pending" });

    const paid = overlay.markSucceeded(id);
    const body = JSON.stringify(stripeEvent("payment_intent.succeeded", paid, { created: Math.floor(Date.now() / 1000) }));
    const webhook = await call(
      new Request(`${API}/api/stripe/webhook`, {
        method: "POST",
        headers: { "Stripe-Signature": await stripeSignatureHeader(WEBHOOK_SECRET, utf8Encode(body), Math.floor(Date.now() / 1000)) },
        body,
      }),
    );
    assert.equal(webhook.status, 200);

    const ready = await json(await call(new Request(`${API}${licenseQuery({ id, client_secret: secret })}`)));
    assert.equal(ready.status, "ready");
    assert.equal(ready.email, "jane@example.com");
    const verified = await verifyLicenseKey(ready.licenseKey as string, TEST_PUBLIC_KEY);
    assert.ok(verified.ok);
    assert.equal(verified.payload.em, "jane@example.com");
    assert.equal(verified.payload.nm, "Jane Doe");
    assert.equal(email.sent.length, 1);
    assert.ok(email.sent[0]!.text.includes(ready.licenseKey as string));

    // Every call reached stripe-mock and passed its validation.
    assert.deepEqual(
      overlay.requests.map((r) => [r.method, r.path.replace(id, ":id"), r.status]),
      [
        ["POST", "/v1/payment_intents", 200],
        ["GET", "/v1/payment_intents/:id", 200],
        ["GET", "/v1/payment_intents/:id", 200],
      ],
    );
  });
});
