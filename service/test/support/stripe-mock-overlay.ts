/**
 * stripe-mock validates every request against Stripe's OpenAPI spec but keeps no state: create
 * returns a random id with a fixture client_secret and no metadata, and retrieve returns a
 * fixture in status "requires_payment_method". This fetch wrapper forwards every call to
 * stripe-mock unchanged (so request shapes are still validated by it) and then overlays the state
 * stripe-mock cannot keep: per-PaymentIntent client_secret, amount, metadata, idempotency, and
 * status "succeeded" once markSucceeded() simulates the buyer paying with Stripe.js.
 */
import { randomBytes } from "../../src/encoding.ts";
import type { FetchFn, PaymentIntent } from "../../src/stripe.ts";

export interface RecordedStripeRequest {
  method: string;
  path: string;
  headers: Headers;
  body: string;
  status: number;
}

export interface StripeMockOverlay {
  fetch: FetchFn;
  paymentIntents: Map<string, PaymentIntent & Record<string, unknown>>;
  requests: RecordedStripeRequest[];
  markSucceeded(id: string): PaymentIntent & Record<string, unknown>;
}

function alnum(length: number): string {
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
  let out = "";
  for (const byte of randomBytes(length)) out += alphabet.charAt(byte % alphabet.length);
  return out;
}

function jsonResponse(value: unknown): Response {
  return new Response(JSON.stringify(value), {
    status: 200,
    headers: { "Content-Type": "application/json", "Stripe-Mock-Overlay": "1" },
  });
}

export function createStripeMockOverlay(options: { baseFetch?: FetchFn; now?: () => number } = {}): StripeMockOverlay {
  const baseFetch: FetchFn = options.baseFetch ?? ((input, init) => fetch(input, init));
  const now = options.now ?? (() => Date.now());
  const paymentIntents = new Map<string, PaymentIntent & Record<string, unknown>>();
  const byIdempotencyKey = new Map<string, string>();
  const requests: RecordedStripeRequest[] = [];

  const overlayFetch: FetchFn = async (input, init) => {
    const request = new Request(input, init);
    const url = new URL(request.url);
    const body = request.method === "POST" ? await request.clone().text() : "";
    const response = await baseFetch(request);
    requests.push({ method: request.method, path: url.pathname, headers: request.headers, body, status: response.status });
    if (!response.ok) return response;

    if (request.method === "POST" && url.pathname === "/v1/payment_intents") {
      const idempotencyKey = request.headers.get("Idempotency-Key");
      const knownId = idempotencyKey ? byIdempotencyKey.get(idempotencyKey) : undefined;
      if (knownId) {
        await response.body?.cancel();
        return jsonResponse(paymentIntents.get(knownId));
      }
      const fixture = (await response.json()) as Record<string, unknown>;
      const params = new URLSearchParams(body);
      const metadata: Record<string, string> = {};
      for (const [key, value] of params) {
        const match = /^metadata\[(.+)\]$/.exec(key);
        if (match?.[1]) metadata[match[1]] = value;
      }
      let id = typeof fixture.id === "string" ? fixture.id : `pi_${alnum(24)}`;
      while (paymentIntents.has(id)) id = `pi_${alnum(24)}`;
      const paymentIntent = {
        ...fixture,
        id,
        object: "payment_intent",
        client_secret: `${id}_secret_${alnum(24)}`,
        amount: Number(params.get("amount")),
        amount_received: 0,
        currency: params.get("currency") ?? "usd",
        receipt_email: params.get("receipt_email"),
        description: params.get("description"),
        metadata,
        status: "requires_payment_method",
        created: Math.floor(now() / 1000),
        livemode: false,
        canceled_at: null,
        cancellation_reason: null,
        last_payment_error: null,
        latest_charge: null,
        next_action: null,
      };
      paymentIntents.set(id, paymentIntent);
      if (idempotencyKey) byIdempotencyKey.set(idempotencyKey, id);
      return jsonResponse(paymentIntent);
    }

    const retrieve = /^\/v1\/payment_intents\/([^/]+)$/.exec(url.pathname);
    const known = retrieve?.[1] ? paymentIntents.get(decodeURIComponent(retrieve[1])) : undefined;
    if (request.method === "GET" && known) {
      await response.body?.cancel();
      return jsonResponse(known);
    }
    return response;
  };

  return {
    fetch: overlayFetch,
    paymentIntents,
    requests,
    markSucceeded(id) {
      const paymentIntent = paymentIntents.get(id);
      if (!paymentIntent) throw new Error(`unknown PaymentIntent ${id}`);
      paymentIntent.status = "succeeded";
      paymentIntent.amount_received = paymentIntent.amount;
      paymentIntent.latest_charge = `ch_${alnum(24)}`;
      return paymentIntent;
    },
  };
}
