/**
 * End-to-end run on this machine:   npm run e2e
 *
 *   this script (browser + Stripe) ──HTTP──▶ service on 127.0.0.1:4201 ──▶ stripe-mock :4210
 *
 * 1. Starts stripe-mock on 4210/4211 if it is not running (and stops it at the end if it did).
 * 2. Starts the Node server (startServer from src/node-server.ts) in this process on port 4201
 *    with a throwaway test env, a temporary data directory and EMAIL_PROVIDER=log. The signing
 *    seed is read from LICENSE_SIGNING_KEY_FILE (default: the repo dev key in ../.dev-keys/) and
 *    is never printed.
 * 3. Runs config → checkout → payment → signed webhook → license fetch over HTTP, then the
 *    success-page-first path, a refund and a recovery request.
 * 4. Verifies the license with WebCrypto against the dev public key (crates/waxseal-core/keys/
 *    license-dev.pub, or WAXSEAL_LICENSE_PUBKEY), independently of the service's own code.
 *
 * The server runs in-process so the script can overlay PaymentIntent state on stateless
 * stripe-mock (test/support/stripe-mock-overlay.ts): every Stripe call still goes to stripe-mock
 * and must pass its validation; the overlay only supplies what stripe-mock cannot remember.
 */
import assert from "node:assert/strict";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { loadConfig } from "../src/config.ts";
import { createEmailSender, type EmailMessage, type EmailSender } from "../src/email.ts";
import type { Logger, LogFields } from "../src/log.ts";
import { SERVICE_DIR, loadNodeEnv, startServer } from "../src/node-server.ts";
import { createStripeMockOverlay } from "../test/support/stripe-mock-overlay.ts";
import { STRIPE_MOCK_URL, ensureStripeMock } from "../test/support/stripe-mock.ts";

const REPO_ROOT = path.resolve(SERVICE_DIR, "..");
const PORT = 4201;
const HOST = "127.0.0.1";
const SITE_ORIGIN = "http://localhost:4200";
const BUYER = { email: "e2e.buyer@example.com", name: "E2E Buyer" };

let stepNumber = 0;
const step = (title: string) => console.log(`\n${++stepNumber}. ${title}`);
const detail = (text: string) => console.log(`   ${text}`);

function serviceLogger(): Logger {
  const print = (level: string, message: string, fields?: LogFields) => {
    const text = `${level}: ${message}${fields && Object.keys(fields).length ? ` ${JSON.stringify(fields)}` : ""}`;
    console.log(text.split("\n").map((line) => `      service │ ${line}`).join("\n"));
  };
  return {
    info: (message, fields) => print("info", message, fields),
    warn: (message, fields) => print("warn", message, fields),
    error: (message, fields) => print("error", message, fields),
  };
}

// --- Independent crypto (WebCrypto + Buffer, not the service's helpers) ----------------------

async function publicKeyOfSeedFile(file: string): Promise<string> {
  const seed = Buffer.from((await readFile(file, "utf8")).trim(), "base64url");
  assert.equal(seed.length, 32, `${file} must hold base64url of a 32-byte seed`);
  const pkcs8 = Buffer.concat([Buffer.from("302e020100300506032b657004220420", "hex"), seed]);
  const key = await crypto.subtle.importKey("pkcs8", pkcs8, { name: "Ed25519" }, true, ["sign"]);
  seed.fill(0);
  pkcs8.fill(0);
  const jwk = await crypto.subtle.exportKey("jwk", key);
  return jwk.x!;
}

async function verifyLicense(licenseKey: string, publicKeyB64url: string): Promise<Record<string, unknown>> {
  assert.match(licenseKey, /^WAX1-[A-Za-z0-9_-]+$/, "license key format");
  const blob = Buffer.from(licenseKey.slice(5), "base64url");
  const payload = blob.subarray(0, blob.length - 64);
  const signature = blob.subarray(blob.length - 64);
  const publicKey = await crypto.subtle.importKey("raw", Buffer.from(publicKeyB64url, "base64url"), { name: "Ed25519" }, false, ["verify"]);
  const message = Buffer.concat([Buffer.from("waxseal-license-v1\n"), payload]);
  const valid = await crypto.subtle.verify({ name: "Ed25519" }, publicKey, signature, message);
  assert.ok(valid, "Ed25519 signature verifies against the public key");
  return JSON.parse(payload.toString("utf8")) as Record<string, unknown>;
}

async function stripeSignature(secret: string, payload: string, timestamp: number): Promise<string> {
  const key = await crypto.subtle.importKey("raw", Buffer.from(secret), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const mac = await crypto.subtle.sign("HMAC", key, Buffer.from(`${timestamp}.${payload}`));
  return `t=${timestamp},v1=${Buffer.from(mac).toString("hex")}`;
}

// --- Main -------------------------------------------------------------------------------------

async function main(): Promise<void> {
  const seedFile = path.resolve(
    SERVICE_DIR,
    process.env.LICENSE_SIGNING_KEY_FILE ?? path.join(REPO_ROOT, ".dev-keys", "license-signing.seed"),
  );
  const expectedPublicKey = (
    process.env.WAXSEAL_LICENSE_PUBKEY ??
    (await readFile(path.join(REPO_ROOT, "crates", "waxseal-core", "keys", "license-dev.pub"), "utf8"))
  ).trim();
  const cleanups: Array<() => Promise<unknown>> = [];

  try {
    console.log("Waxseal license service: end-to-end run (Stripe test mode via stripe-mock; nothing leaves this machine)");

    step("Start stripe-mock");
    const mock = await ensureStripeMock();
    cleanups.push(() => mock.stop());
    detail(`stripe-mock ${mock.version} at ${mock.url} (${mock.startedHere ? "started for this run" : "already running; left running"})`);

    step("Start the license service on port 4201");
    const seedPublicKey = await publicKeyOfSeedFile(seedFile);
    detail(`signing seed: ${path.relative(REPO_ROOT, seedFile)} (contents not printed)`);
    detail(`its public key: ${seedPublicKey}`);
    assert.equal(seedPublicKey, expectedPublicKey, "the signing seed must match the app's dev public key");

    const webhookSecret = `whsec_e2e${Buffer.from(crypto.getRandomValues(new Uint8Array(16))).toString("hex")}`;
    const dataDir = await mkdtemp(path.join(tmpdir(), "waxseal-e2e-"));
    cleanups.push(() => rm(dataDir, { recursive: true, force: true }));
    const { env } = await loadNodeEnv({
      envFile: null,
      processEnv: {}, // never pick up real keys from the shell
      overrides: {
        STRIPE_SECRET_KEY: "sk_test_waxsealE2E",
        STRIPE_PUBLISHABLE_KEY: "pk_test_waxsealE2E",
        STRIPE_WEBHOOK_SECRET: webhookSecret,
        STRIPE_API_BASE: STRIPE_MOCK_URL,
        LICENSE_SIGNING_KEY_FILE: seedFile,
        PRICE_CENTS: "7900",
        REGULAR_PRICE_CENTS: "9900",
        LAUNCH_PRICING: "true",
        CURRENCY: "usd",
        SITE_URL: SITE_ORIGIN,
        ALLOWED_ORIGINS: SITE_ORIGIN,
        EMAIL_PROVIDER: "log",
      },
    });
    const log = serviceLogger();
    const overlay = createStripeMockOverlay();
    const emails: EmailMessage[] = [];
    const logSender = createEmailSender(loadConfig(env), { fetch, log });
    const countingSender: EmailSender = {
      provider: logSender.provider,
      async send(message) {
        const result = await logSender.send(message);
        emails.push(message);
        return result;
      },
    };
    let server;
    try {
      server = await startServer({
        env,
        port: PORT,
        host: HOST,
        dataDir,
        log,
        accessLog: false,
        deps: { fetch: overlay.fetch, email: countingSender },
      });
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === "EADDRINUSE") {
        throw new Error(`port ${PORT} is already in use; stop the dev server (npm run dev) and run again`);
      }
      throw error;
    }
    const running = server;
    cleanups.push(() => running.close());
    detail(`listening on ${running.url}; data in a temporary directory; EMAIL_PROVIDER=log`);

    const api = async (method: "GET" | "POST", pathAndQuery: string, body?: unknown, headers: Record<string, string> = {}) => {
      const response = await fetch(`${running.url}${pathAndQuery}`, {
        method,
        headers: { Origin: SITE_ORIGIN, ...(body === undefined ? {} : { "Content-Type": "application/json" }), ...headers },
        body: body === undefined ? undefined : typeof body === "string" ? body : JSON.stringify(body),
      });
      return { status: response.status, headers: response.headers, json: (await response.json()) as Record<string, unknown> };
    };
    const licenseUrl = (id: string, secret: string) =>
      `/api/license?payment_intent=${encodeURIComponent(id)}&client_secret=${encodeURIComponent(secret)}`;
    const deliver = async (type: string, object: unknown, eventId = `evt_e2e${Date.now()}${Math.floor(Math.random() * 1e6)}`) => {
      const payload = JSON.stringify({
        id: eventId,
        object: "event",
        api_version: null,
        created: Math.floor(Date.now() / 1000),
        livemode: false,
        pending_webhooks: 1,
        request: { id: null, idempotency_key: null },
        type,
        data: { object },
      });
      const response = await fetch(`${running.url}/api/stripe/webhook`, {
        method: "POST",
        headers: {
          "Content-Type": "application/json; charset=utf-8",
          "Stripe-Signature": await stripeSignature(webhookSecret, payload, Math.floor(Date.now() / 1000)),
        },
        body: payload,
      });
      return { status: response.status, json: (await response.json()) as Record<string, unknown>, eventId };
    };

    step("GET /api/health and /api/config (as the buy page on http://localhost:4200)");
    const health = await api("GET", "/api/health");
    assert.deepEqual([health.status, health.json], [200, { ok: true }]);
    const config = await api("GET", "/api/config");
    assert.equal(config.status, 200);
    assert.equal(config.headers.get("Access-Control-Allow-Origin"), SITE_ORIGIN);
    assert.deepEqual(config.json, {
      publishableKey: "pk_test_waxsealE2E",
      currency: "usd",
      priceCents: 7900,
      regularPriceCents: 9900,
      launchPricing: true,
      testMode: true,
      productName: "Waxseal",
    });
    detail(`health ok; price US$79.00 (regular US$99.00, launch pricing), test mode, CORS allows ${SITE_ORIGIN}`);

    step("POST /api/checkout (creates a PaymentIntent on stripe-mock)");
    const idempotencyKey = crypto.randomUUID();
    const checkout = await api("POST", "/api/checkout", { ...BUYER, idempotencyKey });
    assert.equal(checkout.status, 200, JSON.stringify(checkout.json));
    const paymentIntentId = checkout.json.paymentIntentId as string;
    const clientSecret = checkout.json.clientSecret as string;
    assert.equal(checkout.json.amount, 7900);
    assert.equal(checkout.json.currency, "usd");
    const sentToStripe = new URLSearchParams(overlay.requests.at(-1)!.body);
    assert.equal(sentToStripe.get("metadata[product]"), "waxseal");
    assert.equal(sentToStripe.get("automatic_payment_methods[enabled]"), "true");
    assert.match(overlay.requests.at(-1)!.headers.get("Idempotency-Key") ?? "", /^waxseal-checkout-/);
    detail(`${paymentIntentId}: 7900 usd, stripe-mock accepted the request (HTTP ${overlay.requests.at(-1)!.status})`);
    const retry = await api("POST", "/api/checkout", { ...BUYER, idempotencyKey });
    assert.equal(retry.json.paymentIntentId, paymentIntentId);
    detail("retry with the same idempotency key returned the same PaymentIntent");

    step("GET /api/license before paying");
    const pending = await api("GET", licenseUrl(paymentIntentId, clientSecret));
    assert.deepEqual([pending.status, pending.json], [200, { status: "pending" }]);
    detail('{"status":"pending"}');

    step("Buyer pays (simulated stripe.confirmPayment with a test card)");
    const paid = overlay.markSucceeded(paymentIntentId);
    detail(`${paymentIntentId} is now ${paid.status}, amount_received ${paid.amount_received}`);

    step("Stripe sends payment_intent.succeeded, signed with the test whsec_ secret");
    const delivered = await deliver("payment_intent.succeeded", paid);
    assert.deepEqual([delivered.status, delivered.json], [200, { received: true }]);
    assert.equal(emails.length, 1, "one license email");
    const redelivered = await deliver("payment_intent.succeeded", paid, delivered.eventId);
    assert.equal(redelivered.status, 200);
    assert.equal(emails.length, 1, "a redelivery does not send a second email");
    const forged = await fetch(`${running.url}/api/stripe/webhook`, {
      method: "POST",
      headers: { "Stripe-Signature": `t=${Math.floor(Date.now() / 1000)},v1=${"0".repeat(64)}` },
      body: "{}",
    });
    assert.equal(forged.status, 400);
    detail("200 {received:true}; redelivery: still one email; forged signature: 400");

    step("GET /api/license (the success page)");
    const ready = await api("GET", licenseUrl(paymentIntentId, clientSecret));
    assert.equal(ready.status, 200);
    assert.equal(ready.json.status, "ready");
    assert.equal(ready.json.email, BUYER.email);
    const licenseKey = ready.json.licenseKey as string;
    const activationUrl = ready.json.activationUrl as string;
    assert.equal(activationUrl, `waxseal://activate?key=${encodeURIComponent(licenseKey)}`);
    assert.ok(emails[0]!.text.includes(licenseKey) && emails[0]!.text.includes(activationUrl), "emailed key matches");
    assert.ok(emails[0]!.text.includes(`${SITE_ORIGIN}/#download`));
    const wrongSecret = await api("GET", licenseUrl(paymentIntentId, `${paymentIntentId}_secret_wrong`));
    assert.equal(wrongSecret.status, 403);
    detail("ready; same key as the email; a wrong client secret gets 403");

    step("Verify the license offline with WebCrypto against the dev public key");
    const payload = await verifyLicense(licenseKey, expectedPublicKey);
    assert.deepEqual(Object.keys(payload), ["v", "lid", "prd", "maj", "em", "nm", "iat", "ed"]);
    assert.equal(payload.v, 1);
    assert.equal(payload.prd, "waxseal");
    assert.equal(payload.maj, 1);
    assert.equal(payload.em, BUYER.email);
    assert.equal(payload.nm, BUYER.name);
    assert.equal(payload.iat, paid.created);
    assert.equal(payload.ed, "standard");
    assert.match(payload.lid as string, /^lic_[0-9A-HJKMNP-TV-Z]{16}$/);
    detail(`signature valid for ${expectedPublicKey}`);
    detail(`payload ${JSON.stringify(payload)}`);

    step("Second purchase: the success page asks before the webhook arrives");
    const second = await api("POST", "/api/checkout", BUYER);
    const secondId = second.json.paymentIntentId as string;
    const secondPaid = overlay.markSucceeded(secondId);
    const early = await api("GET", licenseUrl(secondId, second.json.clientSecret as string));
    assert.equal(early.json.status, "ready");
    assert.equal(emails.length, 1, "the success page path does not email");
    await deliver("payment_intent.succeeded", secondPaid);
    assert.equal(emails.length, 2, "the webhook emails it once");
    assert.ok(emails[1]!.text.includes(early.json.licenseKey as string), "same key in the email");
    await verifyLicense(early.json.licenseKey as string, expectedPublicKey);
    detail(`${secondId}: issued on demand, then emailed once by the webhook with the same key`);

    step("Refund the first purchase, then request recovery for the buyer's address");
    const refund = await deliver("charge.refunded", {
      id: `ch_e2e${Date.now()}`,
      object: "charge",
      amount: 7900,
      amount_refunded: 7900,
      refunded: true,
      currency: "usd",
      payment_intent: paymentIntentId,
    });
    assert.equal(refund.status, 200);
    const recover = await api("POST", "/api/recover", { email: BUYER.email.toUpperCase() });
    assert.deepEqual([recover.status, recover.json], [200, { ok: true }]);
    const unknown = await api("POST", "/api/recover", { email: "nobody@example.com" });
    assert.deepEqual([unknown.status, unknown.json], [200, { ok: true }]);
    for (let waited = 0; emails.length < 3 && waited < 5000; waited += 50) await new Promise((r) => setTimeout(r, 50));
    assert.equal(emails.length, 3, "exactly one recovery email");
    assert.equal(emails[2]!.to, BUYER.email);
    assert.ok(emails[2]!.text.includes(early.json.licenseKey as string), "recovery includes the kept license");
    assert.ok(!emails[2]!.text.includes(licenseKey), "recovery leaves out the refunded license");
    detail("refund recorded; recovery answered {ok:true} for known and unknown addresses; one email, refunded key left out");

    console.log("\nAll checks passed.\n");
    console.log(`License key (verifies against the dev public key ${expectedPublicKey}):\n${licenseKey}\n`);
    console.log(`Deep link:\n${activationUrl}\n`);
  } finally {
    for (const cleanup of cleanups.reverse()) {
      await cleanup().catch((error: unknown) => console.error(`cleanup failed: ${String(error)}`));
    }
  }
}

main().catch((error: unknown) => {
  console.error(`\nE2E FAILED: ${error instanceof Error ? error.stack ?? error.message : String(error)}`);
  process.exitCode = 1;
});
