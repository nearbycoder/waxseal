# Waxseal license service

Checkout and license service for Waxseal. It creates Stripe PaymentIntents for the buy page,
turns successful payments into signed offline license keys, emails them, and re-sends them on
request. Everything runs through one host-agnostic function in `src/handler.ts`:

```ts
handle(request: Request, env: Env, deps?: Deps): Promise<Response>
```

It uses Web-standard APIs only (fetch, Request/Response, URL, `crypto.subtle`, TextEncoder) and
calls Stripe's REST API directly, with no SDK and no runtime dependencies. The same code runs on
Cloudflare Workers (`src/worker.ts`) and on Node (`src/node-server.ts`).

> **Nothing is deployed and payments are not live.** For Stripe setup, keys, email, deployment
> and refunds, see [`../PAYMENTS.md`](../PAYMENTS.md). The HTTP contract and license format are
> in [`../docs/spec/license-and-payments.md`](../docs/spec/license-and-payments.md).

## Requirements

- Node 22.18 or later (developed on Node 26). Node runs the TypeScript sources directly, so
  there is no build step.
- [stripe-mock](https://github.com/stripe/stripe-mock) for the integration tests and
  `npm run e2e`: `brew install stripe/stripe-mock/stripe-mock`. Both start it on ports 4210
  (HTTP) and 4211 (HTTPS) if it is not already running there, and stop it when they are done.
  It is never run on its default port, 12111.

## Commands

| Command | What it does |
| --- | --- |
| `npm install` | Installs TypeScript and Node types (dev only). |
| `npm test` | Runs every test with `node:test`. |
| `npm run typecheck` | Checks the handler path against Web APIs only (no Node types, so a `node:` import fails), then checks the Node adapter, tests and scripts. |
| `npm run e2e` | Runs stripe-mock and the service on 127.0.0.1:4201, then a full purchase over HTTP. Prints a license key verified against the dev public key. |
| `npm run dev` | Runs the local server on http://127.0.0.1:4201 and restarts it when sources change. |
| `npm start` | Same as `npm run dev`, without restarting on changes. |

## Run it locally

```sh
cp .env.example .env.local     # gitignored; option A uses stripe-mock, option B your Stripe test account
stripe-mock -http-port 4210 -https-port 4211 &   # option A only
npm run dev
```

On startup the server prints its mode, storage file, allowed origins, and any variables that
are missing. It prints variable names only, never values. Data is stored in
`service/.data/store.json` (gitignored, mode 0600). Emails go to the terminal because
`EMAIL_PROVIDER=log`. The signing key comes from `LICENSE_SIGNING_KEY_FILE`, which defaults in
`.env.example` to the repo's development key `../.dev-keys/license-signing.seed`. Its public half
is `crates/waxseal-core/keys/license-dev.pub`.

```sh
curl -s localhost:4201/api/health
curl -s -H 'Origin: http://localhost:4200' localhost:4201/api/config
curl -s -X POST -H 'Content-Type: application/json' \
  -d '{"email":"jane@example.com","name":"Jane Doe","idempotencyKey":"5a1c…"}' localhost:4201/api/checkout
```

Webhooks need a signed `Stripe-Signature`. Against your Stripe test account, forward real
events with the Stripe CLI:
`stripe listen --forward-to localhost:4201/api/stripe/webhook --events payment_intent.succeeded,charge.refunded`.
Against stripe-mock, see how `scripts/e2e.ts` signs fabricated events.

| Variable (Node adapter only) | Default | Meaning |
| --- | --- | --- |
| `PORT` | `4201` | Listen port. |
| `HOST` | `127.0.0.1` | Listen address. |
| `DATA_DIR` | `.data` | Where `store.json` lives (relative to `service/`). |
| `TRUST_PROXY` | `false` | Take the client IP from the last `X-Forwarded-For` hop. Only use it behind your own reverse proxy. |
| `LICENSE_SIGNING_KEY_FILE` | — | A file holding `LICENSE_SIGNING_KEY` (trimmed). |

If `ALLOWED_ORIGINS` is unset and the Stripe key is not a live key, the Node server allows
`http://localhost:4200` and `http://127.0.0.1:4200`, the marketing site's dev server.

## Tests

`npm test` runs six files (110 tests). Only `stripe-mock.test.ts` touches the network, and only
`localhost:4210`.

| File | Covers | Stripe |
| --- | --- | --- |
| `test/license.test.ts` | The cross-language test vector (payload bytes, public key, exact `license_key`). Signing is deterministic. Parsing accepts wrapped and indented keys and any case of `WAX1-`. It rejects tampered payloads and signatures, the wrong key, padding, foreign characters, non-canonical bits, keys over 2048 characters, and `v`/`prd` checks fail. Also license ids, deep links and base64url. | none |
| `test/webhook.test.ts` | Signatures: valid, wrong secret, changed body, missing or malformed header, older or newer than 300 s, several `v1` values. Issuing, storing and emailing a license. Idempotency: redeliveries, new event ids and concurrent deliveries give one key and one email. Payments below the price, a short `amount_received`, another currency, another product or the other mode are rejected. The email fails then succeeds on retry. Refunds. Live mode refuses the dev and test keys. Size and method limits. | none: events are fabricated and signed with a test `whsec_` |
| `test/api.test.ts` | `/api/config` (pricing and mode). `/api/checkout`: validation, server-side price, the `Idempotency-Key` binding, 415/413/405, Stripe errors as 502. `/api/license`: pending, ready, on-demand issuance without email, 403/404/400/422/502. `/api/recover`: re-sending, no enumeration, `waitUntil`, 3/hour per email, 10/hour per IP, refunded licenses left out. CORS. Unexpected errors. | **FakeStripe**: in-memory, stateful (status, `client_secret`, metadata, idempotency) |
| `test/email.test.ts` | Templates (key, deep link, download link, HTML escaping, brand voice), the Resend and Postmark request shapes and errors, the log provider, provider selection. | none (recording fetch) |
| `test/adapters.test.ts` | MemoryStore, FileStore, the KV adapter (TTL of at least 60 s), config parsing, `.env.local` and `LICENSE_SIGNING_KEY_FILE` loading, and the Worker entry with a fake KV binding, `waitUntil` and `CF-Connecting-IP`. | none |
| `test/stripe-mock.test.ts` | The real request shapes, which stripe-mock validates against Stripe's OpenAPI spec: create (exact form body, `Idempotency-Key`), retrieve, Stripe's error shape (400/401), `/api/license` 403/404 against stripe-mock fixtures, and a full purchase with the state overlay. | **stripe-mock** (`test/support/stripe-mock-overlay.ts` adds the state for the last test) |

stripe-mock is stateless. `create` returns a random id with a fixture `client_secret` and no
metadata, and `retrieve` always returns status `requires_payment_method`. Wherever
PaymentIntent state matters, the tests use FakeStripe. The full-flow test and `npm run e2e`
instead wrap fetch with `createStripeMockOverlay`. That wrapper still sends every call to
stripe-mock, so stripe-mock still validates each request. Afterwards it adds the state
stripe-mock cannot keep: the PaymentIntent's own secret, amount and metadata, idempotency, and
`succeeded` once the script "pays".

If stripe-mock is not installed, `stripe-mock.test.ts` is skipped. Set `REQUIRE_STRIPE_MOCK=1`
to make that a failure instead.

## The e2e run

`npm run e2e` (`scripts/e2e.ts`):

1. Starts stripe-mock if needed, then the Node server in-process on 127.0.0.1:4201. The server
   uses a throwaway test env, a temporary data directory and the signing seed from
   `LICENSE_SIGNING_KEY_FILE` (default `../.dev-keys/license-signing.seed`). It ignores your
   shell's Stripe variables, and it never prints the seed.
2. Runs `/api/health` and `/api/config`, then `/api/checkout`, which creates a PaymentIntent
   on stripe-mock. A retry with the same idempotency key returns the same PaymentIntent. Then
   it checks `/api/license` (pending), simulates the payment, sends a signed
   `payment_intent.succeeded`, redelivers it, and fetches `/api/license` (ready). A forged
   signature gets 400 and a wrong client secret gets 403.
3. Verifies the key with WebCrypto against `crates/waxseal-core/keys/license-dev.pub` (or
   `WAXSEAL_LICENSE_PUBKEY`). This uses its own HMAC and Ed25519 code, not the service's.
4. Runs the success-page-first path, a `charge.refunded`, and `/api/recover`, then prints the
   license key and its `waxseal://activate?key=…` link.

The server runs in-process so the script can overlay PaymentIntent state on stateless
stripe-mock. Every service call still goes over HTTP to port 4201.

## Layout

```
src/handler.ts          routing, CORS, endpoints, error mapping   (Web APIs only)
src/license.ts          WAX1 format: sign (Ed25519 via PKCS#8-wrapped seed), verify, license ids
src/stripe.ts           REST client (form-encoded fetch), webhook signature verification
src/fulfillment.ts      eligibility, idempotent issuance, once-only email, refunds, email index
src/email.ts            providers: log, resend, postmark;  src/email-templates.ts: the two emails
src/config.ts           env → validated config (problems by variable name, never values)
src/store.ts            Store interface, KV adapter, in-memory store
src/http.ts, encoding.ts, validation.ts, log.ts
src/worker.ts           Cloudflare Workers entry
src/node-server.ts      Node entry (node:http, .env.local, file store)  ·  src/file-store.ts
test/                   node:test suites; test/support/ fakes, stripe-mock launcher and overlay
scripts/e2e.ts          end-to-end run
wrangler.toml.example   Workers config template (copy to the gitignored wrangler.toml)
```

## Design notes

- **One key per payment, without transactions.** The license id is
  `lic_` + Crockford-base32(SHA-256("waxseal-license-id-v1\n" + PaymentIntent id)), the first 16
  bytes, 5 bits each. `iat` is the PaymentIntent's `created`, and the email and name come from
  its metadata. Ed25519 is deterministic. So the webhook, the success page, retries and
  concurrent isolates all sign identical bytes, even on eventually consistent KV. The worst
  case under a cross-region race is a duplicate email carrying the same key.
- **Email once, from the webhook.** `/api/license` can issue a license on demand, but it never
  sends the email. The webhook sends it once, and records that under `emailed:<pi>`. If sending
  fails, the webhook answers 500 so that Stripe redelivers the event. The license is already
  stored, so the redelivery only retries the email.
- **Each storage key has one writer path**, so concurrent paths never overwrite each other's
  fields:
  - `pi:<id>` holds the license record.
  - `emailed:<id>` records that the license email was sent.
  - `refund:<id>` holds refund details.
  - `email:<sha256>` indexes PaymentIntents by buyer email.
  - `rl:…` holds rate-limit counters, which expire.
- **Amount check.** A payment qualifies when `metadata.product == "waxseal"`, the currency
  matches, the mode matches, and both `amount` and `amount_received` are at least the lower of
  `PRICE_CENTS` and `REGULAR_PRICE_CENTS`. That way a checkout started just before launch
  pricing ends still earns a license.
- **Checkout idempotency.** The client's `idempotencyKey` is hashed together with the email,
  name, amount and currency to form Stripe's `Idempotency-Key`. A double submit returns the
  same PaymentIntent. A changed email gets a new PaymentIntent instead of Stripe's
  `idempotency_error`. Nobody can retrieve another buyer's PaymentIntent by guessing a key.
- **Safety rails.** Live mode refuses to sign with the dev or test-vector key. Test mode logs a
  warning when it signs with any other key, in case that key is the production key. The service
  also rejects Stripe keys from mixed modes, and a non-https `STRIPE_API_BASE` in live mode.
