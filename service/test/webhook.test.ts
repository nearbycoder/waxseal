/** POST /api/stripe/webhook with fabricated events signed by a test whsec_ secret (no network). */
import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { hexEncode, utf8Encode } from "../src/encoding.ts";
import { getLicenseRecord, storageKeys } from "../src/fulfillment.ts";
import { verifyLicenseKey } from "../src/license.ts";
import { computeStripeSignature, stripeSignatureHeader, verifyStripeSignature } from "../src/stripe.ts";
import {
  SITE_URL,
  TEST_PUBLIC_KEY,
  TEST_SEED,
  WEBHOOK_SECRET,
  harness,
  json,
  licenseQuery,
  stripeEvent,
  succeededPaymentIntent,
} from "./support/helpers.ts";

describe("Stripe-Signature verification", () => {
  const body = utf8Encode('{"id":"evt_1","object":"event"}');
  const now = 1_764_460_800;

  it("accepts a correct v1 within tolerance", async () => {
    const header = await stripeSignatureHeader(WEBHOOK_SECRET, body, now);
    assert.deepEqual(await verifyStripeSignature(body, header, WEBHOOK_SECRET, now + 299), { ok: true, timestamp: now });
  });

  it("matches Stripe's documented scheme: HMAC-SHA256 keyed by the whole whsec_ string over `t.body`", async () => {
    const key = await crypto.subtle.importKey("raw", utf8Encode(WEBHOOK_SECRET), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
    const mac = new Uint8Array(await crypto.subtle.sign("HMAC", key, utf8Encode(`${now}.{"id":"evt_1","object":"event"}`)));
    assert.equal(hexEncode(await computeStripeSignature(WEBHOOK_SECRET, now, body)), hexEncode(mac));
  });

  it("rejects a wrong secret, a changed body and a missing or malformed header", async () => {
    const header = await stripeSignatureHeader(WEBHOOK_SECRET, body, now);
    const wrongSecret = await stripeSignatureHeader("whsec_other", body, now);
    assert.equal((await verifyStripeSignature(body, wrongSecret, WEBHOOK_SECRET, now)).ok, false);
    assert.deepEqual(await verifyStripeSignature(utf8Encode('{"id":"evt_2"}'), header, WEBHOOK_SECRET, now), {
      ok: false,
      reason: "no_matching_signature",
    });
    assert.deepEqual(await verifyStripeSignature(body, null, WEBHOOK_SECRET, now), { ok: false, reason: "missing_header" });
    for (const bad of ["v1=abc", `t=${now}`, "t=12x,v1=00", "garbage"]) {
      assert.deepEqual(await verifyStripeSignature(body, bad, WEBHOOK_SECRET, now), { ok: false, reason: "malformed_header" }, bad);
    }
  });

  it("rejects timestamps more than 300 s old or ahead", async () => {
    const header = await stripeSignatureHeader(WEBHOOK_SECRET, body, now);
    assert.deepEqual(await verifyStripeSignature(body, header, WEBHOOK_SECRET, now + 301), {
      ok: false,
      reason: "timestamp_out_of_tolerance",
    });
    assert.deepEqual(await verifyStripeSignature(body, header, WEBHOOK_SECRET, now - 301), {
      ok: false,
      reason: "timestamp_out_of_tolerance",
    });
    assert.ok((await verifyStripeSignature(body, header, WEBHOOK_SECRET, now - 300)).ok);
  });

  it("accepts any matching v1 among several, ignoring v0 and unknown schemes", async () => {
    const good = (await stripeSignatureHeader(WEBHOOK_SECRET, body, now)).split(",")[1]!;
    const header = `t=${now},v0=${"1".repeat(64)},v1=${"0".repeat(64)},v1=nothex,${good},v9=zzz`;
    assert.ok((await verifyStripeSignature(body, header, WEBHOOK_SECRET, now)).ok);
    const onlyV0 = `t=${now},v0=${good.slice(3)}`;
    assert.equal((await verifyStripeSignature(body, onlyV0, WEBHOOK_SECRET, now)).ok, false);
  });
});

describe("POST /api/stripe/webhook", () => {
  it("issues, stores and emails a license for payment_intent.succeeded", async () => {
    const h = harness();
    const paymentIntent = succeededPaymentIntent();
    const response = await h.webhook(stripeEvent("payment_intent.succeeded", paymentIntent));
    assert.equal(response.status, 200);
    assert.deepEqual(await json(response), { received: true });
    assert.equal(response.headers.get("Access-Control-Allow-Origin"), null, "no CORS on the webhook");

    const record = await getLicenseRecord(h.store, paymentIntent.id);
    assert.ok(record);
    assert.equal(record.email, "jane@example.com");
    assert.equal(record.name, "Jane Doe");
    assert.equal(record.iat, paymentIntent.created);
    assert.equal(record.issuedVia, "webhook");
    const verified = await verifyLicenseKey(record.licenseKey, TEST_PUBLIC_KEY);
    assert.ok(verified.ok);
    assert.deepEqual(verified.payload, {
      v: 1,
      lid: record.licenseId,
      prd: "waxseal",
      maj: 1,
      em: "jane@example.com",
      nm: "Jane Doe",
      iat: paymentIntent.created,
      ed: "standard",
    });

    assert.equal(h.email.sent.length, 1);
    const [message] = h.email.sent;
    assert.equal(message!.to, "jane@example.com");
    assert.equal(message!.subject, "Your Waxseal license");
    assert.ok(message!.text.includes(record.licenseKey));
    assert.ok(message!.text.includes(`waxseal://activate?key=${record.licenseKey}`));
    assert.ok(message!.text.includes(`${SITE_URL}/#download`));
    assert.ok(message!.html.includes(`href="waxseal://activate?key=${record.licenseKey}"`));
    assert.ok(await h.store.get(storageKeys.emailed(paymentIntent.id)));
  });

  it("is idempotent per PaymentIntent: redeliveries and new events give the same key and one email", async () => {
    const h = harness();
    const paymentIntent = succeededPaymentIntent();
    const event = stripeEvent("payment_intent.succeeded", paymentIntent);
    for (let i = 0; i < 3; i++) assert.equal((await h.webhook(event)).status, 200);
    const first = await getLicenseRecord(h.store, paymentIntent.id);
    // A different event id for the same PaymentIntent (Stripe can send duplicates).
    assert.equal((await h.webhook(stripeEvent("payment_intent.succeeded", paymentIntent))).status, 200);
    const again = await getLicenseRecord(h.store, paymentIntent.id);
    assert.equal(again!.licenseKey, first!.licenseKey);
    assert.equal(h.email.sent.length, 1);
  });

  it("produces the same key when deliveries race in one process", async () => {
    const h = harness();
    const paymentIntent = succeededPaymentIntent();
    const responses = await Promise.all(
      Array.from({ length: 5 }, () => h.webhook(stripeEvent("payment_intent.succeeded", paymentIntent))),
    );
    assert.deepEqual(responses.map((r) => r.status), [200, 200, 200, 200, 200]);
    assert.equal(h.email.sent.length, 1);
  });

  it("derives the same key on any path for the same PaymentIntent (no shared storage needed)", async () => {
    const paymentIntent = succeededPaymentIntent();
    const a = harness();
    await a.webhook(stripeEvent("payment_intent.succeeded", paymentIntent));
    const b = harness();
    b.stripe.put(paymentIntent);
    const viaSuccessPage = await json(await b.get(licenseQuery(paymentIntent)));
    assert.equal(viaSuccessPage.licenseKey, (await getLicenseRecord(a.store, paymentIntent.id))!.licenseKey);
  });

  it("rejects bad signatures with 400 and stores nothing", async () => {
    const h = harness();
    const paymentIntent = succeededPaymentIntent();
    const event = stripeEvent("payment_intent.succeeded", paymentIntent);
    const cases = [
      await h.webhook(event, { secret: "whsec_wrong" }),
      await h.webhook(event, { signatureHeader: null }),
      await h.webhook(event, { signatureHeader: "t=1,v1=deadbeef" }),
      await h.webhook(event, { bodyOverride: JSON.stringify({ ...event, livemode: false, id: "evt_other" }) }),
      await h.webhook(event, { timestamp: Math.floor(h.clock.now / 1000) - 301 }),
      await h.webhook(event, { timestamp: Math.floor(h.clock.now / 1000) + 301 }),
    ];
    for (const response of cases) {
      assert.equal(response.status, 400);
      assert.equal((await json(response)).error, "invalid_signature");
    }
    assert.equal(await getLicenseRecord(h.store, paymentIntent.id), null);
    assert.equal(h.email.sent.length, 0);
  });

  it("accepts a header carrying several v1 signatures (secret rotation)", async () => {
    const h = harness();
    const event = stripeEvent("payment_intent.succeeded", succeededPaymentIntent());
    const body = JSON.stringify(event);
    const t = Math.floor(h.clock.now / 1000);
    const real = await stripeSignatureHeader(WEBHOOK_SECRET, utf8Encode(body), t);
    const old = await stripeSignatureHeader("whsec_previous_secret", utf8Encode(body), t);
    const header = `${old},${real.split(",")[1]}`;
    assert.equal((await h.webhook(event, { signatureHeader: header })).status, 200);
    assert.equal(h.email.sent.length, 1);
  });

  it("acknowledges but does not issue when the amount is below the price", async () => {
    const h = harness();
    const paymentIntent = succeededPaymentIntent({ amount: 100, amount_received: 100 });
    const response = await h.webhook(stripeEvent("payment_intent.succeeded", paymentIntent));
    assert.equal(response.status, 200);
    assert.equal(await getLicenseRecord(h.store, paymentIntent.id), null);
    assert.equal(h.email.sent.length, 0);
    assert.ok(h.log.lines.some((line) => line.level === "error" && line.fields?.reason === "amount_too_low"));
  });

  it("does not issue when amount_received is short even if amount is right", async () => {
    const h = harness();
    const paymentIntent = succeededPaymentIntent({ amount: 7900, amount_received: 790 });
    await h.webhook(stripeEvent("payment_intent.succeeded", paymentIntent));
    assert.equal(await getLicenseRecord(h.store, paymentIntent.id), null);
  });

  it("does not issue for another currency", async () => {
    const h = harness();
    const paymentIntent = succeededPaymentIntent({ currency: "eur" });
    assert.equal((await h.webhook(stripeEvent("payment_intent.succeeded", paymentIntent))).status, 200);
    assert.equal(await getLicenseRecord(h.store, paymentIntent.id), null);
    assert.ok(h.log.lines.some((line) => line.fields?.reason === "currency_mismatch"));
  });

  it("accepts the launch price after launch pricing ends (purchase started before the switch)", async () => {
    const h = harness({ env: { LAUNCH_PRICING: "false" } });
    const paymentIntent = succeededPaymentIntent({ amount: 7900, amount_received: 7900 });
    await h.webhook(stripeEvent("payment_intent.succeeded", paymentIntent));
    assert.ok(await getLicenseRecord(h.store, paymentIntent.id));
  });

  it("ignores PaymentIntents that are not Waxseal purchases", async () => {
    const h = harness();
    const paymentIntent = succeededPaymentIntent({ metadata: { email: "jane@example.com" } });
    assert.equal((await h.webhook(stripeEvent("payment_intent.succeeded", paymentIntent))).status, 200);
    assert.equal(await getLicenseRecord(h.store, paymentIntent.id), null);
  });

  it("ignores events from the other Stripe mode", async () => {
    const h = harness();
    const paymentIntent = succeededPaymentIntent({ livemode: true });
    const response = await h.webhook(stripeEvent("payment_intent.succeeded", paymentIntent, { livemode: true }));
    assert.equal(response.status, 200);
    assert.equal(await getLicenseRecord(h.store, paymentIntent.id), null);
  });

  it("answers 200 to event types it does not handle", async () => {
    const h = harness();
    const response = await h.webhook(stripeEvent("customer.created", { id: "cus_1", object: "customer" }));
    assert.equal(response.status, 200);
    assert.deepEqual(await json(response), { received: true });
  });

  it("returns 500 when the email fails, keeps the license, and sends it on redelivery", async () => {
    const h = harness();
    const paymentIntent = succeededPaymentIntent();
    const event = stripeEvent("payment_intent.succeeded", paymentIntent);
    h.email.failures = 1;
    const failed = await h.webhook(event);
    assert.equal(failed.status, 500);
    assert.equal((await json(failed)).error, "email_failed");
    const stored = await getLicenseRecord(h.store, paymentIntent.id);
    assert.ok(stored, "license stored before the email attempt");
    assert.equal(h.email.sent.length, 0);

    assert.equal((await h.webhook(event)).status, 200);
    assert.equal(h.email.sent.length, 1);
    assert.ok(h.email.sent[0]!.text.includes(stored.licenseKey));
    assert.equal((await getLicenseRecord(h.store, paymentIntent.id))!.licenseKey, stored.licenseKey);
  });

  it("records charge.refunded against the PaymentIntent", async () => {
    const h = harness();
    const paymentIntent = succeededPaymentIntent();
    await h.webhook(stripeEvent("payment_intent.succeeded", paymentIntent));
    const charge = {
      id: "ch_1",
      object: "charge",
      amount: 7900,
      amount_refunded: 7900,
      refunded: true,
      currency: "usd",
      payment_intent: paymentIntent.id,
    };
    assert.equal((await h.webhook(stripeEvent("charge.refunded", charge))).status, 200);
    const refund = JSON.parse((await h.store.get(storageKeys.refund(paymentIntent.id)))!);
    assert.equal(refund.fullyRefunded, true);
    assert.equal(refund.amountRefunded, 7900);
    // The license itself is untouched: offline keys cannot be revoked.
    assert.ok(await getLicenseRecord(h.store, paymentIntent.id));

    // A stale partial-refund event delivered late does not overwrite the full refund.
    await h.webhook(stripeEvent("charge.refunded", { ...charge, amount_refunded: 1000, refunded: false }));
    assert.equal(JSON.parse((await h.store.get(storageKeys.refund(paymentIntent.id)))!).amountRefunded, 7900);
  });

  it("answers 503 when the webhook secret is not configured", async () => {
    const h = harness({ env: { STRIPE_WEBHOOK_SECRET: "" } });
    const response = await h.webhook(stripeEvent("payment_intent.succeeded", succeededPaymentIntent()));
    assert.equal(response.status, 503);
    assert.equal((await json(response)).error, "not_configured");
  });

  it("refuses to sign live-mode licenses with the development or test-vector key", async () => {
    const h = harness({
      env: { STRIPE_SECRET_KEY: "sk_live_x", STRIPE_PUBLISHABLE_KEY: "pk_live_x", LICENSE_SIGNING_KEY: TEST_SEED },
    });
    const paymentIntent = succeededPaymentIntent({ livemode: true });
    const response = await h.webhook(stripeEvent("payment_intent.succeeded", paymentIntent, { livemode: true }));
    assert.equal(response.status, 503);
    assert.equal(await getLicenseRecord(h.store, paymentIntent.id), null);
    const logged = h.log.lines.find((line) => line.message === "service is not fully configured");
    assert.deepEqual(logged?.fields?.variables, ["LICENSE_SIGNING_KEY"]);
    assert.match(String(logged?.fields?.detail), /development or test key/);
  });

  it("warns once when test mode signs with a key that is not a known development key", async () => {
    const quiet = harness();
    await quiet.webhook(stripeEvent("payment_intent.succeeded", succeededPaymentIntent()));
    assert.ok(!quiet.log.lines.some((line) => line.level === "warn"), "the test-vector key is a known test key");

    const otherKey = Buffer.from(new Uint8Array(32).fill(42)).toString("base64url");
    const h = harness({ env: { LICENSE_SIGNING_KEY: otherKey } });
    await h.webhook(stripeEvent("payment_intent.succeeded", succeededPaymentIntent()));
    await h.webhook(stripeEvent("payment_intent.succeeded", succeededPaymentIntent()));
    const warnings = h.log.lines.filter((line) => line.level === "warn" && /test card/.test(line.message));
    assert.equal(warnings.length, 1);
    assert.equal(h.email.sent.length, 2, "it still issues");
  });

  it("rejects oversized bodies with 413 and other methods with 405", async () => {
    const h = harness();
    const huge = JSON.stringify(stripeEvent("customer.created", { pad: "x".repeat(600 * 1024) }));
    const tooBig = await h.call(
      new Request("https://api.waxseal.example/api/stripe/webhook", {
        method: "POST",
        headers: { "Stripe-Signature": "t=1,v1=00" },
        body: huge,
      }),
    );
    assert.equal(tooBig.status, 413);
    const declared = await h.call(
      new Request("https://api.waxseal.example/api/stripe/webhook", {
        method: "POST",
        headers: { "Content-Length": String(10 * 1024 * 1024), "Stripe-Signature": "t=1,v1=00" },
        body: "{}",
      }),
    );
    assert.equal(declared.status, 413);
    const get = await h.call(new Request("https://api.waxseal.example/api/stripe/webhook"));
    assert.equal(get.status, 405);
    assert.equal(get.headers.get("Allow"), "POST");
  });
});
