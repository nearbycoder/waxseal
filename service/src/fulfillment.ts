/**
 * Turning a succeeded PaymentIntent into a stored, emailed license, idempotently.
 *
 * Idempotency does not depend on storage consistency (Cloudflare KV is eventually consistent and
 * has no compare-and-swap): the license payload is a pure function of the PaymentIntent (license
 * id derived from its id, `iat` = its `created`, email and name from its metadata), and Ed25519 is
 * deterministic, so any two paths that issue for the same payment produce byte-identical keys.
 *
 * Storage layout (one writer per key, so concurrent paths never clobber each other's fields):
 *   pi:<payment_intent_id>        LicenseRecord
 *   emailed:<payment_intent_id>   EmailedMarker   (the license email went out)
 *   refund:<payment_intent_id>    RefundRecord    (from charge.refunded)
 *   email:<sha256(email)>         EmailIndex      (payment intents bought with that address)
 *   rl:<scope>:<hash>:<hour>      counter         (rate limits, expire on their own)
 */
import { requireConfigured, type Config } from "./config.ts";
import { licenseEmail, recoveryEmail } from "./email-templates.ts";
import type { EmailSender } from "./email.ts";
import { sha256Hex } from "./encoding.ts";
import {
  LICENSE_EDITION,
  LICENSE_MAJOR,
  PRODUCT_ID,
  activationUrl,
  licenseIdForPaymentIntent,
  type LicensePayload,
  type LicenseSigner,
} from "./license.ts";
import { isRecord, type Logger } from "./log.ts";
import { getJson, putJson, type Store } from "./store.ts";
import type { Charge, PaymentIntent } from "./stripe.ts";
import { NAME_MAX_CHARS, cleanName, isValidEmail, normalizeEmail, truncateChars } from "./validation.ts";

export interface LicenseRecord {
  v: 1;
  paymentIntentId: string;
  licenseId: string;
  licenseKey: string;
  email: string;
  name: string;
  /** License `iat` (Unix seconds) = the PaymentIntent's `created`. */
  iat: number;
  amount: number;
  currency: string;
  livemode: boolean;
  /** When this service first stored the record (ISO 8601). */
  storedAt: string;
  issuedVia: "webhook" | "license_endpoint";
}

export interface EmailedMarker {
  at: string;
  provider: string;
  messageId: string | null;
}

export interface RefundRecord {
  paymentIntentId: string;
  chargeId: string;
  amount: number;
  amountRefunded: number;
  currency: string;
  fullyRefunded: boolean;
  eventId: string;
  recordedAt: string;
}

interface EmailIndex {
  paymentIntents: string[];
}

export const storageKeys = {
  license: (paymentIntentId: string) => `pi:${paymentIntentId}`,
  emailed: (paymentIntentId: string) => `emailed:${paymentIntentId}`,
  refund: (paymentIntentId: string) => `refund:${paymentIntentId}`,
  emailIndex: (emailHash: string) => `email:${emailHash}`,
};

export interface FulfillmentContext {
  config: Config;
  store: Store;
  signer: () => Promise<LicenseSigner>;
  email: () => EmailSender;
  log: Logger;
  now: () => number;
  /** Identity of the underlying storage, for in-process coalescing of concurrent work. */
  scope: object;
}

export type IneligibleReason =
  | "not_waxseal"
  | "not_succeeded"
  | "livemode_mismatch"
  | "currency_mismatch"
  | "amount_too_low"
  | "missing_email"
  | "malformed";

export type Eligibility =
  | { ok: true; email: string; name: string }
  | { ok: false; reason: IneligibleReason; detail: string };

/** Decides whether a PaymentIntent earns a license, and with which email and name. */
export function checkEligibility(paymentIntent: PaymentIntent, config: Config): Eligibility {
  const no = (reason: IneligibleReason, detail: string): Eligibility => ({ ok: false, reason, detail });
  const metadata = paymentIntent.metadata ?? {};
  if (metadata.product !== PRODUCT_ID) return no("not_waxseal", "metadata.product is not waxseal");
  if (paymentIntent.status !== "succeeded") return no("not_succeeded", `status is ${paymentIntent.status}`);
  if (typeof paymentIntent.livemode === "boolean" && paymentIntent.livemode === config.testMode) {
    return no("livemode_mismatch", `livemode=${paymentIntent.livemode} but the service is in ${config.testMode ? "test" : "live"} mode`);
  }
  if (paymentIntent.currency.toLowerCase() !== config.currency) {
    return no("currency_mismatch", `currency ${paymentIntent.currency}, expected ${config.currency}`);
  }
  const received = paymentIntent.amount_received ?? paymentIntent.amount;
  if (paymentIntent.amount < config.minimumAcceptedCents || received < config.minimumAcceptedCents) {
    return no("amount_too_low", `amount ${paymentIntent.amount} (received ${received}), minimum ${config.minimumAcceptedCents}`);
  }
  if (!Number.isSafeInteger(paymentIntent.created) || paymentIntent.created <= 0) {
    return no("malformed", "created is not a Unix timestamp");
  }
  const email = normalizeEmail(metadata.email ?? paymentIntent.receipt_email ?? "");
  if (!isValidEmail(email)) return no("missing_email", "no valid buyer email on the PaymentIntent");
  const name = truncateChars(cleanName(metadata.name ?? ""), NAME_MAX_CHARS);
  return { ok: true, email, name };
}

const inflight = new WeakMap<object, Map<string, Promise<unknown>>>();

/** Runs `work` once per key at a time within this process/isolate; concurrent callers share it. */
function coalesce<T>(scope: object, key: string, work: () => Promise<T>): Promise<T> {
  let running = inflight.get(scope);
  if (!running) {
    running = new Map();
    inflight.set(scope, running);
  }
  const existing = running.get(key);
  if (existing) return existing as Promise<T>;
  const map = running;
  const promise = work().finally(() => map.delete(key));
  map.set(key, promise);
  return promise;
}

export function isLicenseRecord(value: unknown): value is LicenseRecord {
  return (
    isRecord(value) &&
    value.v === 1 &&
    typeof value.paymentIntentId === "string" &&
    typeof value.licenseKey === "string" &&
    typeof value.licenseId === "string" &&
    typeof value.email === "string"
  );
}

export async function getLicenseRecord(store: Store, paymentIntentId: string): Promise<LicenseRecord | null> {
  const record = await getJson<unknown>(store, storageKeys.license(paymentIntentId));
  return isLicenseRecord(record) ? record : null;
}

/**
 * Returns the license for an eligible PaymentIntent, signing and storing it the first time.
 * Safe to call any number of times, from any path, concurrently.
 */
export function issueLicense(
  ctx: FulfillmentContext,
  paymentIntent: PaymentIntent,
  eligibility: { email: string; name: string },
  via: LicenseRecord["issuedVia"],
): Promise<{ record: LicenseRecord; created: boolean }> {
  return coalesce(ctx.scope, `issue:${paymentIntent.id}`, async () => {
    const existing = await getLicenseRecord(ctx.store, paymentIntent.id);
    if (existing) return { record: existing, created: false };

    const signer = await ctx.signer();
    const payload: LicensePayload = {
      v: 1,
      lid: await licenseIdForPaymentIntent(paymentIntent.id),
      prd: PRODUCT_ID,
      maj: LICENSE_MAJOR,
      em: eligibility.email,
      nm: eligibility.name,
      iat: paymentIntent.created,
      ed: LICENSE_EDITION,
    };
    const record: LicenseRecord = {
      v: 1,
      paymentIntentId: paymentIntent.id,
      licenseId: payload.lid,
      licenseKey: await signer.sign(payload),
      email: payload.em,
      name: payload.nm,
      iat: payload.iat,
      amount: paymentIntent.amount_received ?? paymentIntent.amount,
      currency: paymentIntent.currency.toLowerCase(),
      livemode: paymentIntent.livemode === true,
      storedAt: new Date(ctx.now()).toISOString(),
      issuedVia: via,
    };
    await putJson(ctx.store, storageKeys.license(paymentIntent.id), record);
    await addToEmailIndex(ctx.store, record.email, record.paymentIntentId);
    ctx.log.info("license issued", { paymentIntent: record.paymentIntentId, licenseId: record.licenseId, via });
    return { record, created: true };
  });
}

/** Sends the license email unless it already went out for this PaymentIntent. */
export function sendLicenseEmailOnce(ctx: FulfillmentContext, record: LicenseRecord): Promise<"sent" | "already_sent"> {
  return coalesce(ctx.scope, `email:${record.paymentIntentId}`, async () => {
    if ((await ctx.store.get(storageKeys.emailed(record.paymentIntentId))) !== null) return "already_sent";
    const sender = ctx.email();
    const message = licenseEmail({
      licenseKey: record.licenseKey,
      activationUrl: activationUrl(record.licenseKey),
      licenseId: record.licenseId,
      email: record.email,
      name: record.name,
      paymentIntentId: record.paymentIntentId,
      siteUrl: siteUrlFor(ctx.config),
    });
    const result = await sender.send({
      to: record.email,
      ...message,
      idempotencyKey: `waxseal-license-${record.paymentIntentId}`,
      tag: "license",
    });
    const marker: EmailedMarker = {
      at: new Date(ctx.now()).toISOString(),
      provider: sender.provider,
      messageId: result.id ?? null,
    };
    await putJson(ctx.store, storageKeys.emailed(record.paymentIntentId), marker);
    ctx.log.info("license email sent", { paymentIntent: record.paymentIntentId, provider: sender.provider });
    return "sent";
  });
}

/** Records a (full or partial) refund. Licenses are verified offline and cannot be revoked. */
export async function recordRefund(ctx: FulfillmentContext, charge: Charge, eventId: string): Promise<RefundRecord | null> {
  const paymentIntentId = typeof charge.payment_intent === "string" ? charge.payment_intent : charge.payment_intent?.id;
  if (!paymentIntentId) return null;
  const key = storageKeys.refund(paymentIntentId);
  const previous = await getJson<RefundRecord>(ctx.store, key);
  // Each charge.refunded event carries the cumulative amount; ignore a stale, out-of-order one.
  if (previous && typeof previous.amountRefunded === "number" && previous.amountRefunded > charge.amount_refunded) {
    return previous;
  }
  const record: RefundRecord = {
    paymentIntentId,
    chargeId: charge.id,
    amount: charge.amount,
    amountRefunded: charge.amount_refunded,
    currency: charge.currency,
    fullyRefunded: charge.refunded === true || charge.amount_refunded >= charge.amount,
    eventId,
    recordedAt: new Date(ctx.now()).toISOString(),
  };
  await putJson(ctx.store, key, record);
  const license = await getLicenseRecord(ctx.store, paymentIntentId);
  ctx.log.info("refund recorded", {
    paymentIntent: paymentIntentId,
    fullyRefunded: record.fullyRefunded,
    licenseId: license?.licenseId ?? null,
  });
  return record;
}

async function addToEmailIndex(store: Store, email: string, paymentIntentId: string): Promise<void> {
  const key = storageKeys.emailIndex(await sha256Hex(email));
  const index = await getJson<EmailIndex>(store, key);
  const ids = index && Array.isArray(index.paymentIntents) ? index.paymentIntents.filter((id) => typeof id === "string") : [];
  if (ids.includes(paymentIntentId)) return;
  ids.push(paymentIntentId);
  await putJson(store, key, { paymentIntents: ids } satisfies EmailIndex);
}

/** Licenses bought with `email` in the current Stripe mode, excluding fully refunded ones. */
export async function licensesForEmail(ctx: FulfillmentContext, email: string): Promise<LicenseRecord[]> {
  const index = await getJson<EmailIndex>(ctx.store, storageKeys.emailIndex(await sha256Hex(email)));
  const ids = index && Array.isArray(index.paymentIntents) ? index.paymentIntents.slice(-20) : [];
  const records: LicenseRecord[] = [];
  for (const id of ids) {
    if (typeof id !== "string") continue;
    const record = await getLicenseRecord(ctx.store, id);
    if (!record || record.email !== email || record.livemode === ctx.config.testMode) continue;
    const refund = await getJson<RefundRecord>(ctx.store, storageKeys.refund(id));
    if (refund?.fullyRefunded) continue;
    records.push(record);
  }
  return records;
}

export async function sendRecoveryEmail(ctx: FulfillmentContext, email: string, records: readonly LicenseRecord[]): Promise<void> {
  const sender = ctx.email();
  const message = recoveryEmail({
    email,
    siteUrl: siteUrlFor(ctx.config),
    licenses: records.map((record) => ({
      licenseKey: record.licenseKey,
      activationUrl: activationUrl(record.licenseKey),
      licenseId: record.licenseId,
      issuedAt: record.iat,
    })),
  });
  await sender.send({ to: email, ...message, tag: "recovery" });
}

/**
 * Fixed-window counter. Returns false once `limit` hits were counted in the window. Best effort
 * on eventually consistent stores; a failed write throws, so callers fail closed.
 */
export async function consumeRateLimit(store: Store, key: string, limit: number, windowSeconds: number): Promise<boolean> {
  const current = Number.parseInt((await store.get(key)) ?? "0", 10) || 0;
  if (current >= limit) return false;
  await store.put(key, String(current + 1), { ttlSeconds: windowSeconds * 2 });
  return true;
}

function siteUrlFor(config: Config): string {
  return requireConfigured(config, "SITE_URL", config.siteUrl);
}
