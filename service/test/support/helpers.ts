/**
 * Shared test fixtures. Unit tests run the handler in-process with:
 *   - FakeStripe (in-memory PaymentIntents with real state: status, client_secret, metadata),
 *   - MemoryStore with a controllable clock,
 *   - CapturingEmail (records messages instead of sending),
 *   - webhook events fabricated here and signed with a test whsec_ secret.
 * Tests that hit stripe-mock live in stripe-mock.test.ts.
 */
import { readFileSync } from "node:fs";
import path from "node:path";
import type { Env } from "../../src/config.ts";
import type { EmailMessage, EmailSender } from "../../src/email.ts";
import { randomBytes, utf8Encode } from "../../src/encoding.ts";
import { handle, type Deps } from "../../src/handler.ts";
import type { Logger, LogFields } from "../../src/log.ts";
import { MemoryStore } from "../../src/store.ts";
import {
  stripeSignatureHeader,
  type CreatePaymentIntentInput,
  type PaymentIntent,
  type StripeClient,
} from "../../src/stripe.ts";

export const SERVICE_DIR = path.resolve(import.meta.dirname, "../..");
export const REPO_ROOT = path.resolve(SERVICE_DIR, "..");

export interface TestVector {
  seed_b64url: string;
  public_key_b64url: string;
  payload: Record<string, unknown>;
  payload_json: string;
  license_key: string;
}

export const VECTOR: TestVector = JSON.parse(
  readFileSync(path.join(REPO_ROOT, "docs/spec/license-test-vector.json"), "utf8"),
) as TestVector;

/** The spec's throwaway test-vector seed (bytes 0x01..0x20). Never the dev or a production key. */
export const TEST_SEED = VECTOR.seed_b64url;
export const TEST_PUBLIC_KEY = VECTOR.public_key_b64url;
export const WEBHOOK_SECRET = "whsec_test_dGhpcy1pcy1hLXRlc3Qtc2VjcmV0LW9ubHk";
export const SITE_URL = "https://waxseal.example";
export const SITE_ORIGIN = "https://waxseal.example";
export const API = "https://api.waxseal.example";
/** 2026-11-30T12:00:00Z */
export const START_MS = Date.UTC(2026, 10, 30, 12, 0, 0);

export function testEnv(overrides: Partial<Env> = {}): Env {
  return {
    STRIPE_SECRET_KEY: "sk_test_unit",
    STRIPE_PUBLISHABLE_KEY: "pk_test_unit",
    STRIPE_WEBHOOK_SECRET: WEBHOOK_SECRET,
    STRIPE_API_BASE: "http://stripe.invalid",
    LICENSE_SIGNING_KEY: TEST_SEED,
    PRICE_CENTS: "7900",
    REGULAR_PRICE_CENTS: "9900",
    LAUNCH_PRICING: "true",
    CURRENCY: "usd",
    SITE_URL,
    ALLOWED_ORIGINS: `${SITE_ORIGIN},http://localhost:4200`,
    EMAIL_PROVIDER: "log",
    ...overrides,
  };
}

function alnum(length: number): string {
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
  let out = "";
  for (const byte of randomBytes(length)) out += alphabet.charAt(byte % alphabet.length);
  return out;
}

export function newPaymentIntentId(): string {
  return `pi_${alnum(24)}`;
}

/** In-memory Stripe with the state stripe-mock cannot keep. Implements idempotency keys too. */
export class FakeStripe implements StripeClient {
  readonly intents = new Map<string, PaymentIntent>();
  readonly createCalls: CreatePaymentIntentInput[] = [];
  readonly retrieveCalls: string[] = [];
  private readonly byIdempotencyKey = new Map<string, string>();
  private readonly now: () => number;
  /** When set, the next call throws it. */
  failWith: Error | undefined;

  constructor(now: () => number) {
    this.now = now;
  }

  async createPaymentIntent(input: CreatePaymentIntentInput): Promise<PaymentIntent> {
    this.throwIfFailing();
    this.createCalls.push(structuredClone(input));
    const existing = input.idempotencyKey ? this.byIdempotencyKey.get(input.idempotencyKey) : undefined;
    if (existing) return structuredClone(this.intents.get(existing)!);
    const id = newPaymentIntentId();
    const paymentIntent: PaymentIntent = {
      id,
      object: "payment_intent",
      amount: input.amount,
      amount_received: 0,
      currency: input.currency,
      status: "requires_payment_method",
      client_secret: `${id}_secret_${alnum(24)}`,
      metadata: { ...input.metadata },
      receipt_email: input.receiptEmail,
      description: input.description,
      created: Math.floor(this.now() / 1000),
      livemode: false,
    };
    this.intents.set(id, paymentIntent);
    if (input.idempotencyKey) this.byIdempotencyKey.set(input.idempotencyKey, id);
    return structuredClone(paymentIntent);
  }

  async retrievePaymentIntent(id: string): Promise<PaymentIntent | null> {
    this.throwIfFailing();
    this.retrieveCalls.push(id);
    const paymentIntent = this.intents.get(id);
    return paymentIntent ? structuredClone(paymentIntent) : null;
  }

  /** What Stripe.js confirmPayment with a working test card does. */
  succeed(id: string): PaymentIntent {
    const paymentIntent = this.intents.get(id);
    if (!paymentIntent) throw new Error(`no PaymentIntent ${id}`);
    paymentIntent.status = "succeeded";
    paymentIntent.amount_received = paymentIntent.amount;
    return structuredClone(paymentIntent);
  }

  put(paymentIntent: PaymentIntent): PaymentIntent {
    this.intents.set(paymentIntent.id, structuredClone(paymentIntent));
    return paymentIntent;
  }

  private throwIfFailing(): void {
    const error = this.failWith;
    if (error) {
      this.failWith = undefined;
      throw error;
    }
  }
}

export class CapturingEmail implements EmailSender {
  readonly provider = "capture";
  readonly sent: EmailMessage[] = [];
  /** Number of upcoming sends that fail. */
  failures = 0;

  async send(message: EmailMessage): Promise<{ id?: string }> {
    if (this.failures > 0) {
      this.failures--;
      throw new Error("simulated email provider outage");
    }
    this.sent.push(message);
    return { id: `msg_${this.sent.length}` };
  }

  to(address: string): EmailMessage[] {
    return this.sent.filter((message) => message.to === address);
  }
}

export interface CapturedLog {
  level: "info" | "warn" | "error";
  message: string;
  fields: LogFields | undefined;
}

export function capturingLogger(): Logger & { lines: CapturedLog[] } {
  const lines: CapturedLog[] = [];
  return {
    lines,
    info: (message, fields) => lines.push({ level: "info", message, fields }),
    warn: (message, fields) => lines.push({ level: "warn", message, fields }),
    error: (message, fields) => lines.push({ level: "error", message, fields }),
  };
}

/** A succeeded, eligible Waxseal PaymentIntent (as Stripe would put it in an event). */
export function succeededPaymentIntent(overrides: Partial<PaymentIntent> = {}): PaymentIntent {
  const id = overrides.id ?? newPaymentIntentId();
  return {
    id,
    object: "payment_intent",
    amount: 7900,
    amount_received: 7900,
    currency: "usd",
    status: "succeeded",
    client_secret: `${id}_secret_${alnum(24)}`,
    metadata: { product: "waxseal", email: "jane@example.com", name: "Jane Doe" },
    receipt_email: "jane@example.com",
    created: Math.floor(START_MS / 1000) - 60,
    livemode: false,
    ...overrides,
  };
}

export function stripeEvent(type: string, object: unknown, overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    id: `evt_${alnum(24)}`,
    object: "event",
    api_version: "2026-10-28",
    created: Math.floor(START_MS / 1000),
    livemode: false,
    pending_webhooks: 1,
    request: { id: null, idempotency_key: null },
    type,
    data: { object },
    ...overrides,
  };
}

export interface WebhookOptions {
  secret?: string;
  /** Unix seconds for t=. Defaults to the harness clock. */
  timestamp?: number;
  /** Replace the whole Stripe-Signature header. */
  signatureHeader?: string | null;
  /** Send this body instead of the signed one (to simulate tampering). */
  bodyOverride?: string;
}

export interface Harness {
  env: Env;
  store: MemoryStore;
  stripe: FakeStripe;
  email: CapturingEmail;
  log: ReturnType<typeof capturingLogger>;
  clock: { now: number };
  deps: Deps;
  call(request: Request, extra?: Partial<Deps>): Promise<Response>;
  /** Waits for work handed to waitUntil (recovery emails). */
  settle(): Promise<void>;
  webhook(event: unknown, options?: WebhookOptions): Promise<Response>;
  get(path: string, origin?: string | null): Promise<Response>;
  post(path: string, body: unknown, options?: { origin?: string | null; headers?: Record<string, string> }): Promise<Response>;
}

export function harness(options: { env?: Partial<Env>; clientIp?: string | null } = {}): Harness {
  const clock = { now: START_MS };
  const now = () => clock.now;
  const store = new MemoryStore(now);
  const stripe = new FakeStripe(now);
  const email = new CapturingEmail();
  const log = capturingLogger();
  const env = testEnv(options.env);
  const background: Promise<unknown>[] = [];
  const deps: Deps = {
    store,
    stripe,
    email,
    log,
    now,
    clientIp: options.clientIp === undefined ? "203.0.113.7" : options.clientIp,
    waitUntil: (promise) => {
      background.push(promise);
    },
  };
  const call = (request: Request, extra: Partial<Deps> = {}) => handle(request, env, { ...deps, ...extra });

  return {
    env,
    store,
    stripe,
    email,
    log,
    clock,
    deps,
    call,
    async settle() {
      while (background.length > 0) await background.shift();
    },
    async webhook(event, webhookOptions = {}) {
      const body = JSON.stringify(event);
      const timestamp = webhookOptions.timestamp ?? Math.floor(clock.now / 1000);
      const header =
        webhookOptions.signatureHeader === undefined
          ? await stripeSignatureHeader(webhookOptions.secret ?? WEBHOOK_SECRET, utf8Encode(body), timestamp)
          : webhookOptions.signatureHeader;
      const headers: Record<string, string> = { "Content-Type": "application/json; charset=utf-8" };
      if (header !== null) headers["Stripe-Signature"] = header;
      return call(
        new Request(`${API}/api/stripe/webhook`, {
          method: "POST",
          headers,
          body: webhookOptions.bodyOverride ?? body,
        }),
      );
    },
    get(pathAndQuery, origin = SITE_ORIGIN) {
      return call(new Request(`${API}${pathAndQuery}`, { headers: origin ? { Origin: origin } : {} }));
    },
    post(pathAndQuery, body, postOptions = {}) {
      const origin = postOptions.origin === undefined ? SITE_ORIGIN : postOptions.origin;
      return call(
        new Request(`${API}${pathAndQuery}`, {
          method: "POST",
          headers: {
            "Content-Type": "application/json",
            ...(origin ? { Origin: origin } : {}),
            ...postOptions.headers,
          },
          body: typeof body === "string" ? body : JSON.stringify(body),
        }),
      );
    },
  };
}

export async function json(response: Response): Promise<Record<string, unknown>> {
  return (await response.json()) as Record<string, unknown>;
}

export function licenseQuery(paymentIntent: Pick<PaymentIntent, "id" | "client_secret">): string {
  return `/api/license?payment_intent=${encodeURIComponent(paymentIntent.id)}&client_secret=${encodeURIComponent(paymentIntent.client_secret ?? "")}`;
}
