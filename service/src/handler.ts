/**
 * The Waxseal checkout and license service as one host-agnostic function:
 *
 *   handle(request, env, deps?) → Promise<Response>
 *
 * Web-standard APIs only (fetch, Request/Response, URL, crypto.subtle, TextEncoder), so it runs
 * unchanged on Cloudflare Workers (src/worker.ts), Node (src/node-server.ts), Deno and edge
 * runtimes. The HTTP contract is docs/spec/license-and-payments.md.
 */
import {
  ConfigError,
  loadConfig,
  requireConfigured,
  requirePricing,
  type Config,
  type Env,
} from "./config.ts";
import { createEmailSender, type EmailSender } from "./email.ts";
import { sha256Hex, timingSafeEqualText, utf8DecodeStrict } from "./encoding.ts";
import {
  checkEligibility,
  consumeRateLimit,
  issueLicense,
  licensesForEmail,
  recordRefund,
  sendLicenseEmailOnce,
  sendRecoveryEmail,
  type FulfillmentContext,
} from "./fulfillment.ts";
import {
  HttpError,
  corsFor,
  errorResponse,
  jsonResponse,
  preflightHeaders,
  readBodyBytes,
  readJsonObject,
  withHeaders,
} from "./http.ts";
import {
  NON_PRODUCTION_PUBLIC_KEYS,
  PRODUCT_ID,
  PRODUCT_NAME,
  activationUrl,
  createLicenseSigner,
  type LicenseSigner,
} from "./license.ts";
import { consoleLogger, describeError, type Logger } from "./log.ts";
import { kvStore, type Store } from "./store.ts";
import {
  StripeApiError,
  createStripeRestClient,
  parseCharge,
  parseEvent,
  parsePaymentIntent,
  verifyStripeSignature,
  type FetchFn,
  type StripeClient,
  type StripeEvent,
} from "./stripe.ts";
import {
  NAME_MAX_CHARS,
  charLength,
  cleanName,
  isClientSecret,
  isIdempotencyKey,
  isPaymentIntentId,
  isValidEmail,
  normalizeEmail,
} from "./validation.ts";

export type { Env } from "./config.ts";

/** Everything the host can inject. All optional; defaults suit Cloudflare Workers. */
export interface Deps {
  /** fetch for Stripe and the email providers (default: global fetch). */
  fetch?: FetchFn;
  /** Clock in milliseconds (default: Date.now). */
  now?: () => number;
  /** Storage (default: the Cloudflare KV binding env.LICENSES). */
  store?: Store;
  /** Stripe client (default: REST client against STRIPE_API_BASE). */
  stripe?: StripeClient;
  /** Email sender (default: chosen by EMAIL_PROVIDER). */
  email?: EmailSender;
  log?: Logger;
  /** The caller's IP as the host knows it; only used to rate-limit /api/recover. */
  clientIp?: string | null;
  /** Keeps work alive after the response (Workers: ctx.waitUntil). Without it, work is awaited. */
  waitUntil?: (promise: Promise<unknown>) => void;
}

export const JSON_BODY_LIMIT = 8 * 1024;
export const WEBHOOK_BODY_LIMIT = 512 * 1024;
export const RECOVER_LIMIT_PER_EMAIL = 3;
export const RECOVER_LIMIT_PER_IP = 10;
export const RECOVER_WINDOW_SECONDS = 3600;
export const PAYMENT_DESCRIPTION = "Waxseal license, version 1 (one person, up to 3 computers)";
export const WEBHOOK_PATH = "/api/stripe/webhook";

interface RequestContext {
  config: Config;
  log: Logger;
  now: () => number;
  clientIp: string | null;
  waitUntil: ((promise: Promise<unknown>) => void) | undefined;
  stripe(): StripeClient;
  /** Throws ConfigError when there is no storage. */
  fulfillment(): FulfillmentContext;
}

interface Route {
  methods: readonly string[];
  run(request: Request, ctx: RequestContext, url: URL): Promise<Response>;
}

const ROUTES = new Map<string, Route>([
  ["/api/health", { methods: ["GET"], run: async () => jsonResponse(200, { ok: true }) }],
  ["/api/config", { methods: ["GET"], run: async (_request, ctx) => publicConfig(ctx) }],
  ["/api/checkout", { methods: ["POST"], run: (request, ctx) => checkout(request, ctx) }],
  ["/api/license", { methods: ["GET"], run: (_request, ctx, url) => license(url, ctx) }],
  ["/api/recover", { methods: ["POST"], run: (request, ctx) => recover(request, ctx) }],
]);

export async function handle(request: Request, env: Env, deps: Deps = {}): Promise<Response> {
  const ctx = createContext(env, deps);
  const url = new URL(request.url);
  const path = url.pathname.length > 1 ? url.pathname.replace(/\/+$/, "") : url.pathname;

  // Stripe calls the webhook server to server: no CORS; the signature is the authentication.
  if (path === WEBHOOK_PATH) {
    if (request.method !== "POST") return errorResponse(405, "method_not_allowed", "Use POST.", { Allow: "POST" });
    return guard(ctx, () => stripeWebhook(request, ctx));
  }

  const cors = corsFor(request.headers.get("Origin"), ctx.config.allowedOrigins);
  if (!cors.allowed) {
    return errorResponse(403, "origin_not_allowed", "This origin may not call the license service.", cors.headers);
  }
  const route = ROUTES.get(path);
  if (!route) return errorResponse(404, "not_found", "No such endpoint.", cors.headers);
  const allow = [...route.methods, "OPTIONS"].join(", ");
  if (request.method === "OPTIONS") {
    return new Response(null, { status: 204, headers: { ...cors.headers, ...preflightHeaders(route.methods), Allow: allow } });
  }
  if (!route.methods.includes(request.method)) {
    return errorResponse(405, "method_not_allowed", `Use ${route.methods.join(" or ")}.`, { ...cors.headers, Allow: allow });
  }
  return withHeaders(await guard(ctx, () => route.run(request, ctx, url)), cors.headers);
}

function createContext(env: Env, deps: Deps): RequestContext {
  const config = loadConfig(env);
  const log = deps.log ?? consoleLogger;
  const now = deps.now ?? (() => Date.now());
  const fetchFn: FetchFn = deps.fetch ?? ((input, init) => fetch(input, init));
  let fulfillment: FulfillmentContext | undefined;
  return {
    config,
    log,
    now,
    clientIp: deps.clientIp ?? null,
    waitUntil: deps.waitUntil,
    stripe() {
      if (deps.stripe) return deps.stripe;
      const secretKey = requireConfigured(config, "STRIPE_SECRET_KEY", config.stripeSecretKey);
      const apiBase = requireConfigured(config, "STRIPE_API_BASE", config.stripeApiBase);
      return createStripeRestClient({ secretKey, apiBase, fetch: fetchFn });
    },
    fulfillment() {
      if (fulfillment) return fulfillment;
      const store = deps.store ?? (env.LICENSES ? kvStore(env.LICENSES) : undefined);
      if (!store) throw new ConfigError(["LICENSES"], "no storage binding or store");
      fulfillment = {
        config,
        store,
        log,
        now,
        scope: deps.store ?? env.LICENSES ?? store,
        signer: () => getSigner(config, log),
        email: () => deps.email ?? createEmailSender(config, { fetch: fetchFn, log }),
      };
      return fulfillment;
    },
  };
}

const signers = new Map<string, Promise<LicenseSigner>>();
const warnedTestModeKeys = new Set<string>();

async function getSigner(config: Config, log: Logger): Promise<LicenseSigner> {
  const seed = requireConfigured(config, "LICENSE_SIGNING_KEY", config.licenseSigningKey);
  let pending = signers.get(seed);
  if (!pending) {
    pending = createLicenseSigner(seed);
    signers.set(seed, pending);
    pending.catch(() => signers.delete(seed));
  }
  const signer = await pending;
  if (!config.testMode && NON_PRODUCTION_PUBLIC_KEYS.has(signer.publicKey)) {
    throw new ConfigError(["LICENSE_SIGNING_KEY"], "a development or test key cannot sign live-mode licenses");
  }
  if (config.testMode && !NON_PRODUCTION_PUBLIC_KEYS.has(signer.publicKey) && !warnedTestModeKeys.has(signer.publicKey)) {
    warnedTestModeKeys.add(signer.publicKey);
    log.warn(
      "Stripe test mode is signing with a key that is not the development key. If it is the production key, anyone with a Stripe test card can obtain working licenses from this deployment.",
      { publicKey: signer.publicKey },
    );
  }
  return signer;
}

async function guard(ctx: RequestContext, run: () => Promise<Response>): Promise<Response> {
  try {
    return await run();
  } catch (error) {
    if (error instanceof HttpError) return errorResponse(error.status, error.code, error.message, error.headers);
    if (error instanceof ConfigError) {
      ctx.log.error("service is not fully configured", { variables: error.variables, detail: error.message });
      return errorResponse(503, "not_configured", "The license service is not fully configured yet.");
    }
    if (error instanceof StripeApiError) {
      ctx.log.error("Stripe request failed", {
        status: error.status,
        type: error.type ?? null,
        code: error.code ?? null,
        requestId: error.requestId ?? null,
        message: error.message,
      });
      return errorResponse(502, "payment_provider_error", "The payment provider could not complete the request. Please try again.");
    }
    ctx.log.error("unhandled error", { error: describeError(error) });
    return errorResponse(500, "internal_error", "Something went wrong. Please try again.");
  }
}

// --- GET /api/config ------------------------------------------------------------------------

function publicConfig(ctx: RequestContext): Response {
  const { config } = ctx;
  const publishableKey = requireConfigured(config, "STRIPE_PUBLISHABLE_KEY", config.stripePublishableKey);
  requirePricing(config);
  return jsonResponse(200, {
    publishableKey,
    currency: config.currency,
    // What checkout charges now. While launch pricing is on, show regularPriceCents crossed out.
    priceCents: config.priceCents,
    regularPriceCents: config.regularPriceCents,
    launchPricing: config.launchPricing,
    testMode: config.testMode,
    productName: PRODUCT_NAME,
  });
}

// --- POST /api/checkout ---------------------------------------------------------------------

async function checkout(request: Request, ctx: RequestContext): Promise<Response> {
  const body = await readJsonObject(request, JSON_BODY_LIMIT);

  const email = typeof body.email === "string" ? normalizeEmail(body.email) : "";
  if (!isValidEmail(email)) throw new HttpError(400, "invalid_email", "Enter a valid email address.");

  let name = "";
  if (body.name !== undefined && body.name !== null) {
    if (typeof body.name !== "string") throw new HttpError(400, "invalid_name", "Name must be text.");
    name = cleanName(body.name);
    if (charLength(name) > NAME_MAX_CHARS) {
      throw new HttpError(400, "invalid_name", `Name must be ${NAME_MAX_CHARS} characters or fewer.`);
    }
  }

  let clientKey: string | undefined;
  if (body.idempotencyKey !== undefined && body.idempotencyKey !== null) {
    if (typeof body.idempotencyKey !== "string" || !isIdempotencyKey(body.idempotencyKey)) {
      throw new HttpError(400, "invalid_idempotency_key", "idempotencyKey must be 1 to 255 printable ASCII characters.");
    }
    clientKey = body.idempotencyKey;
  }

  const { config } = ctx;
  requirePricing(config);
  const stripe = ctx.stripe();
  const amount = config.priceCents;
  // Bind the client's key to what is being bought, so a retry returns the same PaymentIntent, a
  // changed email or name gets a new one (instead of Stripe's idempotency_error), and nobody can
  // fetch another buyer's PaymentIntent by guessing a key alone.
  const idempotencyKey = clientKey
    ? `waxseal-checkout-${await sha256Hex([clientKey, email, name, amount, config.currency].join("\n"))}`
    : undefined;
  const metadata: Record<string, string> = { product: PRODUCT_ID, email };
  if (name) metadata.name = name;

  const paymentIntent = await stripe.createPaymentIntent({
    amount,
    currency: config.currency,
    receiptEmail: email,
    description: PAYMENT_DESCRIPTION,
    metadata,
    idempotencyKey,
  });
  if (typeof paymentIntent.client_secret !== "string" || paymentIntent.client_secret === "") {
    throw new StripeApiError(200, "PaymentIntent has no client_secret", "invalid_response");
  }
  ctx.log.info("checkout started", { paymentIntent: paymentIntent.id, amount: paymentIntent.amount });
  return jsonResponse(200, {
    clientSecret: paymentIntent.client_secret,
    paymentIntentId: paymentIntent.id,
    amount: paymentIntent.amount,
    currency: paymentIntent.currency,
  });
}

// --- GET /api/license?payment_intent=…&client_secret=… -------------------------------------

async function license(url: URL, ctx: RequestContext): Promise<Response> {
  const paymentIntentId = url.searchParams.get("payment_intent") ?? "";
  const clientSecret = url.searchParams.get("client_secret") ?? "";
  if (!isPaymentIntentId(paymentIntentId) || !isClientSecret(clientSecret)) {
    throw new HttpError(400, "invalid_request", "payment_intent and client_secret are required.");
  }

  const paymentIntent = await ctx.stripe().retrievePaymentIntent(paymentIntentId);
  if (!paymentIntent) throw new HttpError(404, "not_found", "No such payment.");
  if (!paymentIntent.client_secret || !timingSafeEqualText(paymentIntent.client_secret, clientSecret)) {
    throw new HttpError(403, "forbidden", "The client secret does not match this payment.");
  }
  if (paymentIntent.metadata?.product !== PRODUCT_ID) throw new HttpError(404, "not_found", "No such payment.");
  if (paymentIntent.status !== "succeeded") return jsonResponse(200, { status: "pending" });

  requirePricing(ctx.config);
  const eligibility = checkEligibility(paymentIntent, ctx.config);
  if (!eligibility.ok) {
    ctx.log.error("no license issued: payment is not eligible", {
      paymentIntent: paymentIntent.id,
      reason: eligibility.reason,
      detail: eligibility.detail,
    });
    throw new HttpError(
      422,
      "payment_mismatch",
      "This payment cannot be turned into a license automatically. Contact support with your order reference.",
    );
  }
  // Same idempotent path as the webhook; the webhook sends the email.
  const { record } = await issueLicense(ctx.fulfillment(), paymentIntent, eligibility, "license_endpoint");
  return jsonResponse(200, {
    status: "ready",
    licenseKey: record.licenseKey,
    activationUrl: activationUrl(record.licenseKey),
    email: record.email,
  });
}

// --- POST /api/recover ----------------------------------------------------------------------

async function recover(request: Request, ctx: RequestContext): Promise<Response> {
  const body = await readJsonObject(request, JSON_BODY_LIMIT);
  const email = typeof body.email === "string" ? normalizeEmail(body.email) : "";
  if (!isValidEmail(email)) throw new HttpError(400, "invalid_email", "Enter a valid email address.");
  const fulfillment = ctx.fulfillment();

  // The answer is identical whether or not licenses exist for the address, and when the host
  // supports waitUntil the lookup and email happen after responding, so timing reveals nothing.
  const work = recoverLicenses(ctx, fulfillment, email).catch((error: unknown) => {
    ctx.log.error("license recovery failed", { error: describeError(error) });
  });
  if (ctx.waitUntil) ctx.waitUntil(work);
  else await work;
  return jsonResponse(200, { ok: true });
}

async function recoverLicenses(ctx: RequestContext, fulfillment: FulfillmentContext, email: string): Promise<void> {
  const window = Math.floor(ctx.now() / 1000 / RECOVER_WINDOW_SECONDS);
  if (ctx.clientIp) {
    const key = `rl:recover-ip:${await sha256Hex(ctx.clientIp)}:${window}`;
    if (!(await consumeRateLimit(fulfillment.store, key, RECOVER_LIMIT_PER_IP, RECOVER_WINDOW_SECONDS))) {
      ctx.log.warn("license recovery rate-limited", { by: "ip" });
      return;
    }
  }
  const key = `rl:recover-email:${await sha256Hex(email)}:${window}`;
  if (!(await consumeRateLimit(fulfillment.store, key, RECOVER_LIMIT_PER_EMAIL, RECOVER_WINDOW_SECONDS))) {
    ctx.log.warn("license recovery rate-limited", { by: "email" });
    return;
  }
  const records = await licensesForEmail(fulfillment, email);
  if (records.length === 0) {
    ctx.log.info("license recovery: no licenses for that address");
    return;
  }
  await sendRecoveryEmail(fulfillment, email, records);
  ctx.log.info("license recovery email sent", { licenses: records.length });
}

// --- POST /api/stripe/webhook ---------------------------------------------------------------

const received = (): Response => jsonResponse(200, { received: true });

async function stripeWebhook(request: Request, ctx: RequestContext): Promise<Response> {
  const secret = requireConfigured(ctx.config, "STRIPE_WEBHOOK_SECRET", ctx.config.stripeWebhookSecret);
  const raw = await readBodyBytes(request, WEBHOOK_BODY_LIMIT);
  const check = await verifyStripeSignature(raw, request.headers.get("Stripe-Signature"), secret, Math.floor(ctx.now() / 1000));
  if (!check.ok) {
    ctx.log.warn("webhook rejected", { reason: check.reason });
    return errorResponse(400, "invalid_signature", "The Stripe-Signature header is missing, malformed, expired or wrong.");
  }

  let parsed: unknown = null;
  try {
    parsed = JSON.parse(utf8DecodeStrict(raw) ?? "");
  } catch {
    // handled below
  }
  const event = parseEvent(parsed);
  if (!event) return errorResponse(400, "invalid_event", "The body is not a Stripe event.");
  if (event.livemode === ctx.config.testMode) {
    ctx.log.warn("webhook ignored: event mode does not match the service mode", { event: event.id, livemode: event.livemode });
    return received();
  }

  switch (event.type) {
    case "payment_intent.succeeded":
      return paymentSucceeded(event, ctx);
    case "charge.refunded":
      return chargeRefunded(event, ctx);
    default:
      return received();
  }
}

async function paymentSucceeded(event: StripeEvent, ctx: RequestContext): Promise<Response> {
  const paymentIntent = parsePaymentIntent(event.data.object);
  if (!paymentIntent) {
    ctx.log.warn("payment_intent.succeeded without a PaymentIntent", { event: event.id });
    return received();
  }
  requirePricing(ctx.config);
  const eligibility = checkEligibility(paymentIntent, ctx.config);
  if (!eligibility.ok) {
    if (eligibility.reason === "not_waxseal") {
      ctx.log.info("webhook ignored: not a Waxseal payment", { event: event.id, paymentIntent: paymentIntent.id });
    } else {
      // Acknowledge (a retry cannot change the payment), but make it loud.
      ctx.log.error("no license issued: payment is not eligible", {
        event: event.id,
        paymentIntent: paymentIntent.id,
        reason: eligibility.reason,
        detail: eligibility.detail,
      });
    }
    return received();
  }

  const fulfillment = ctx.fulfillment();
  const { record } = await issueLicense(fulfillment, paymentIntent, eligibility, "webhook");
  try {
    await sendLicenseEmailOnce(fulfillment, record);
  } catch (error) {
    // The license is stored and the success page can show it. Answer non-2xx so Stripe redelivers
    // the event; the redelivery finds the license and retries only the email.
    ctx.log.error("license email failed; Stripe will redeliver the event", {
      paymentIntent: record.paymentIntentId,
      error: describeError(error),
    });
    return errorResponse(500, "email_failed", "The license is stored but the email could not be sent.");
  }
  return received();
}

async function chargeRefunded(event: StripeEvent, ctx: RequestContext): Promise<Response> {
  const charge = parseCharge(event.data.object);
  if (!charge) {
    ctx.log.warn("charge.refunded without a charge", { event: event.id });
    return received();
  }
  await recordRefund(ctx.fulfillment(), charge, event.id);
  return received();
}
