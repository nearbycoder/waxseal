/**
 * Stripe over plain fetch: no SDK, Web APIs only. Requests are
 * `application/x-www-form-urlencoded` with bracketed keys, as Stripe's REST API expects.
 */
import { concatBytes, hexDecode, hexEncode, timingSafeEqual, utf8Encode } from "./encoding.ts";
import { isRecord } from "./log.ts";

export type FetchFn = (input: string | URL | Request, init?: RequestInit) => Promise<Response>;

export interface PaymentIntent {
  id: string;
  object: string;
  amount: number;
  amount_received?: number;
  currency: string;
  status: string;
  client_secret?: string | null;
  metadata?: Record<string, string> | null;
  receipt_email?: string | null;
  description?: string | null;
  created: number;
  livemode?: boolean;
}

export interface Charge {
  id: string;
  object: string;
  payment_intent?: string | { id: string } | null;
  amount: number;
  amount_refunded: number;
  refunded?: boolean;
  currency: string;
  livemode?: boolean;
}

export interface StripeEvent {
  id: string;
  object: string;
  type: string;
  created: number;
  livemode: boolean;
  data: { object: unknown };
}

export interface CreatePaymentIntentInput {
  amount: number;
  currency: string;
  receiptEmail: string;
  description: string;
  metadata: Record<string, string>;
  /** Sent as the Idempotency-Key header. */
  idempotencyKey?: string | undefined;
}

export interface StripeClient {
  createPaymentIntent(input: CreatePaymentIntentInput): Promise<PaymentIntent>;
  /** Resolves null when Stripe answers 404 (no such PaymentIntent on this account and mode). */
  retrievePaymentIntent(id: string): Promise<PaymentIntent | null>;
}

export class StripeApiError extends Error {
  readonly status: number;
  readonly type: string | undefined;
  readonly code: string | undefined;
  readonly requestId: string | undefined;

  constructor(status: number, message: string, type?: string, code?: string, requestId?: string) {
    super(message);
    this.name = "StripeApiError";
    this.status = status;
    this.type = type;
    this.code = code;
    this.requestId = requestId;
  }
}

/** Flattens nested objects/arrays into Stripe's bracket notation: `metadata[email]=…`. */
export function formEncode(params: Record<string, unknown>): string {
  const out = new URLSearchParams();
  const add = (key: string, value: unknown): void => {
    if (value === undefined || value === null) return;
    if (Array.isArray(value)) {
      value.forEach((item, index) => add(`${key}[${index}]`, item));
    } else if (typeof value === "object") {
      for (const [child, item] of Object.entries(value)) add(`${key}[${child}]`, item);
    } else {
      out.append(key, String(value));
    }
  };
  for (const [key, value] of Object.entries(params)) add(key, value);
  return out.toString();
}

export interface StripeRestOptions {
  secretKey: string;
  /** STRIPE_API_BASE: https://api.stripe.com, or http://localhost:4210 for stripe-mock. */
  apiBase: string;
  fetch?: FetchFn;
  timeoutMs?: number;
}

export interface StripeRestClient extends StripeClient {
  /** Low-level call, exposed for tests. */
  request(
    method: "GET" | "POST",
    path: string,
    params?: Record<string, unknown>,
    headers?: Record<string, string>,
  ): Promise<Record<string, unknown>>;
}

export function createStripeRestClient(options: StripeRestOptions): StripeRestClient {
  const fetchFn: FetchFn = options.fetch ?? ((input, init) => fetch(input, init));
  const apiBase = options.apiBase.replace(/\/+$/, "");
  const timeoutMs = options.timeoutMs ?? 15_000;

  async function request(
    method: "GET" | "POST",
    path: string,
    params?: Record<string, unknown>,
    headers: Record<string, string> = {},
  ): Promise<Record<string, unknown>> {
    const init: RequestInit = {
      method,
      headers: {
        Authorization: `Bearer ${options.secretKey}`,
        Accept: "application/json",
        ...(method === "POST" ? { "Content-Type": "application/x-www-form-urlencoded" } : {}),
        ...headers,
      },
      signal: AbortSignal.timeout(timeoutMs),
    };
    if (method === "POST") init.body = formEncode(params ?? {});
    let response: Response;
    try {
      response = await fetchFn(`${apiBase}${path}`, init);
    } catch (error) {
      throw new StripeApiError(0, `could not reach Stripe: ${String(error)}`, "api_connection_error");
    }
    const text = await response.text();
    let body: unknown = null;
    try {
      body = JSON.parse(text);
    } catch {
      // handled below
    }
    const requestId = response.headers.get("request-id") ?? undefined;
    if (!response.ok) {
      const error = isRecord(body) && isRecord(body.error) ? body.error : {};
      throw new StripeApiError(
        response.status,
        typeof error.message === "string" ? error.message : `Stripe responded ${response.status}`,
        typeof error.type === "string" ? error.type : undefined,
        typeof error.code === "string" ? error.code : undefined,
        requestId,
      );
    }
    if (!isRecord(body)) throw new StripeApiError(response.status, "Stripe returned a non-JSON body", "invalid_response");
    return body;
  }

  return {
    request,
    async createPaymentIntent(input) {
      const body = await request(
        "POST",
        "/v1/payment_intents",
        {
          amount: input.amount,
          currency: input.currency,
          automatic_payment_methods: { enabled: true },
          receipt_email: input.receiptEmail,
          description: input.description,
          metadata: input.metadata,
        },
        input.idempotencyKey ? { "Idempotency-Key": input.idempotencyKey } : {},
      );
      return asPaymentIntent(body);
    },
    async retrievePaymentIntent(id) {
      try {
        return asPaymentIntent(await request("GET", `/v1/payment_intents/${encodeURIComponent(id)}`));
      } catch (error) {
        if (error instanceof StripeApiError && error.status === 404) return null;
        throw error;
      }
    },
  };
}

/** Narrows an untrusted object to the PaymentIntent fields the service relies on, or null. */
export function parsePaymentIntent(value: unknown): PaymentIntent | null {
  if (!isRecord(value)) return null;
  const { id, object, amount, currency, status, created } = value;
  if (
    object !== "payment_intent" ||
    typeof id !== "string" ||
    typeof amount !== "number" ||
    typeof currency !== "string" ||
    typeof status !== "string" ||
    typeof created !== "number"
  ) {
    return null;
  }
  const metadata: Record<string, string> = {};
  if (isRecord(value.metadata)) {
    for (const [key, item] of Object.entries(value.metadata)) if (typeof item === "string") metadata[key] = item;
  }
  return {
    id,
    object,
    amount,
    currency,
    status,
    created,
    metadata,
    ...(typeof value.amount_received === "number" ? { amount_received: value.amount_received } : {}),
    client_secret: typeof value.client_secret === "string" ? value.client_secret : null,
    receipt_email: typeof value.receipt_email === "string" ? value.receipt_email : null,
    ...(typeof value.livemode === "boolean" ? { livemode: value.livemode } : {}),
  };
}

function asPaymentIntent(body: Record<string, unknown>): PaymentIntent {
  const paymentIntent = parsePaymentIntent(body);
  if (!paymentIntent) throw new StripeApiError(200, "unexpected PaymentIntent shape from Stripe", "invalid_response");
  return paymentIntent;
}

export function parseCharge(value: unknown): Charge | null {
  if (!isRecord(value)) return null;
  const { id, object, amount, amount_refunded, currency } = value;
  if (
    object !== "charge" ||
    typeof id !== "string" ||
    typeof amount !== "number" ||
    typeof amount_refunded !== "number" ||
    typeof currency !== "string"
  ) {
    return null;
  }
  const pi = value.payment_intent;
  return {
    id,
    object,
    amount,
    amount_refunded,
    currency,
    refunded: value.refunded === true,
    payment_intent: typeof pi === "string" ? pi : isRecord(pi) && typeof pi.id === "string" ? { id: pi.id } : null,
  };
}

export function parseEvent(value: unknown): StripeEvent | null {
  if (!isRecord(value)) return null;
  const { id, object, type, created, livemode, data } = value;
  if (
    object !== "event" ||
    typeof id !== "string" ||
    typeof type !== "string" ||
    typeof created !== "number" ||
    typeof livemode !== "boolean" ||
    !isRecord(data)
  ) {
    return null;
  }
  return { id, object, type, created, livemode, data: { object: data.object } };
}

// ---------------------------------------------------------------------------------------------
// Webhook signatures: `Stripe-Signature: t=<unix>,v1=<hex hmac>[,v1=…][,v0=…]`, where
// v1 = HMAC-SHA256(key = the whole whsec_… string, message = `${t}.${raw body}`).

export const WEBHOOK_TOLERANCE_SECONDS = 300;

export type SignatureCheck =
  | { ok: true; timestamp: number }
  | { ok: false; reason: "missing_header" | "malformed_header" | "no_matching_signature" | "timestamp_out_of_tolerance" };

export async function computeStripeSignature(
  secret: string,
  timestamp: number,
  payload: Uint8Array,
): Promise<Uint8Array<ArrayBuffer>> {
  const key = await crypto.subtle.importKey("raw", utf8Encode(secret), { name: "HMAC", hash: "SHA-256" }, false, [
    "sign",
  ]);
  const message = concatBytes(utf8Encode(`${timestamp}.`), payload);
  return new Uint8Array(await crypto.subtle.sign("HMAC", key, message));
}

/** Builds a header value the way Stripe does (for tests, the e2e script and local tooling). */
export async function stripeSignatureHeader(secret: string, payload: Uint8Array, timestamp: number): Promise<string> {
  return `t=${timestamp},v1=${hexEncode(await computeStripeSignature(secret, timestamp, payload))}`;
}

/**
 * Verifies a webhook against the raw request bytes. Every v1 candidate is compared in constant
 * time (Stripe sends several while a secret is being rolled); v0 and unknown schemes are ignored.
 */
export async function verifyStripeSignature(
  payload: Uint8Array,
  header: string | null,
  secret: string,
  nowSeconds: number,
  toleranceSeconds: number = WEBHOOK_TOLERANCE_SECONDS,
): Promise<SignatureCheck> {
  if (!header) return { ok: false, reason: "missing_header" };
  if (header.length > 8192) return { ok: false, reason: "malformed_header" };
  let timestamp: number | undefined;
  const candidates: string[] = [];
  for (const part of header.split(",")) {
    const eq = part.indexOf("=");
    if (eq <= 0) continue;
    const key = part.slice(0, eq).trim();
    const value = part.slice(eq + 1).trim();
    if (key === "t" && timestamp === undefined) {
      if (!/^\d{1,12}$/.test(value)) return { ok: false, reason: "malformed_header" };
      timestamp = Number(value);
    } else if (key === "v1") {
      candidates.push(value);
    }
  }
  if (timestamp === undefined || candidates.length === 0) return { ok: false, reason: "malformed_header" };

  const expected = await computeStripeSignature(secret, timestamp, payload);
  let matched = false;
  for (const candidate of candidates) {
    const bytes = hexDecode(candidate);
    // No early exit: check every candidate.
    if (bytes && timingSafeEqual(bytes, expected)) matched = true;
  }
  if (!matched) return { ok: false, reason: "no_matching_signature" };
  if (Math.abs(nowSeconds - timestamp) > toleranceSeconds) return { ok: false, reason: "timestamp_out_of_tolerance" };
  return { ok: true, timestamp };
}
