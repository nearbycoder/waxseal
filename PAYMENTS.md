# Payments and licensing: operator guide

> **Status: nothing is deployed and payments are not live.** No Stripe, Cloudflare or email
> account has been created or configured for Waxseal. This guide is the plan, with exact
> commands, for when a host is chosen and sales open.
>
> - Code: [`service/`](service/README.md) (run and test it locally there).
> - Contract (license format, HTTP API, environment):
>   [`docs/spec/license-and-payments.md`](docs/spec/license-and-payments.md).

Contents:
[How a purchase works](#1-how-a-purchase-works) ·
[Environment](#2-environment-variables) ·
[Stripe](#3-stripe-setup) ·
[Buy and success pages](#4-the-buy-success-and-recover-pages) ·
[Signing key](#5-license-signing-key-production) ·
[Email](#6-email-provider) ·
[Deploy to Cloudflare](#7-deploy-cloudflare-workers) ·
[Other hosts](#8-other-hosts) ·
[Refunds](#9-refunds) ·
[Operations](#10-operations) ·
[Go-live checklist](#11-go-live-checklist) ·
[Open questions](#12-open-questions)

## 1. How a purchase works

1. The buy page calls `GET /api/config` and renders Stripe's Payment Element on Waxseal's own
   page. Stripe Checkout (the Stripe-hosted page) is not used.
2. On submit, the page calls `POST /api/checkout {email, name, idempotencyKey}`. The service
   creates a PaymentIntent at the price set by its own configuration, never one sent by the
   browser, and returns its `clientSecret`.
3. The page calls `stripe.confirmPayment(…)`, and Stripe redirects to `SITE_URL/success/`.
4. Stripe sends `payment_intent.succeeded` to `POST /api/stripe/webhook`. The service:
   - verifies the signature;
   - checks that the payment is a Waxseal payment in the right mode, currency and amount;
   - signs the license, stores it, and emails it once.
5. The success page polls `GET /api/license?payment_intent=…&client_secret=…` until it answers
   `ready`, then shows the key, a Copy button and an **Open in Waxseal** button
   (`waxseal://activate?key=…`). If the webhook is late, this call issues the license itself.
   The email still comes from the webhook.
6. `/recover/` posts `POST /api/recover {email}`. The answer is always `{"ok":true}`, so it
   never reveals whether an address has bought anything. Existing licenses for that address are
   re-sent by email, at most 3 times per hour per address and 10 requests per hour per IP.

**One payment always gives the same key.** The license id is derived from the PaymentIntent id,
`iat` is the PaymentIntent's creation time, the email and name come from its metadata, and
Ed25519 signatures are deterministic. The webhook, the success page, retries and concurrent
requests therefore all produce the same key, without a transactional database.

The app checks keys offline with the public key built into it. Nothing in this flow ever asks
the app, or the buyer's computer, for anything.

## 2. Environment variables

Missing or invalid values make the endpoints that need them answer `503 not_configured`. The
service logs the variable's name, never its value.

| Variable | Secret | Example | Notes |
| --- | --- | --- | --- |
| `STRIPE_SECRET_KEY` | yes | `rk_live_…` / `sk_test_…` | A restricted key is recommended ([§3](#3-stripe-setup)). Its mode must match the publishable key. |
| `STRIPE_PUBLISHABLE_KEY` | no | `pk_live_…` / `pk_test_…` | Sent to the browser by `/api/config`. |
| `STRIPE_WEBHOOK_SECRET` | yes | `whsec_…` | Comes from the webhook endpoint. Test and live mode each have their own. |
| `STRIPE_API_BASE` | no | `https://api.stripe.com` (default) | `http://localhost:4210` for stripe-mock. Must be https in live mode. |
| `LICENSE_SIGNING_KEY` | yes | base64url of a 32-byte seed | Surrounding whitespace is ignored. Live mode refuses the dev and test-vector keys. |
| `PRICE_CENTS` | no | `7900` (default) | The launch price. |
| `REGULAR_PRICE_CENTS` | no | `9900` (default) | |
| `LAUNCH_PRICING` | no | `true` (default) | `true` charges `PRICE_CENTS`; `false` charges `REGULAR_PRICE_CENTS`. |
| `CURRENCY` | no | `usd` (default) | |
| `SITE_URL` | no | `https://nearbycoder.github.io/waxseal-site` | Used for the links in emails: `/#download`, `/recover/`, `/refund/`. Required in live mode. In test mode it defaults to `http://localhost:4200`. |
| `ALLOWED_ORIGINS` | no | `https://nearbycoder.github.io` | Comma-separated **origins** (scheme, host and port; no path). If empty, no browser page can call the API. |
| `EMAIL_PROVIDER` | no | `log` (default), `resend`, `postmark` | `log` only prints emails to the logs. |
| `EMAIL_FROM` | no | `Waxseal <licenses@example.com>` | Required for `resend` and `postmark`. The domain must be verified with the provider. |
| `EMAIL_API_KEY` | yes | Resend API key / Postmark server token | Required for `resend` and `postmark`. |
| `LICENSES` | binding | KV namespace | Storage. On other hosts, the adapter supplies a store instead ([§8](#8-other-hosts)). |

`GET /api/config` returns `priceCents`, which is **what checkout charges now**. While
`launchPricing` is true, show `regularPriceCents` crossed out next to it.

## 3. Stripe setup

### Test mode first

1. **Keys.** In Developers → API keys, use the test publishable key (`pk_test_…`). For the
   secret key, create a **restricted key** with **PaymentIntents: Write** and every other
   resource set to None. That is all the service calls. Use it as `STRIPE_SECRET_KEY`. A
   standard `sk_test_…` also works.
2. **Payment methods.** In Settings → Payment methods, enable cards, plus Apple Pay, Google Pay
   and Link if you want them. The service creates PaymentIntents with
   `automatic_payment_methods[enabled]=true`, so whatever is enabled there appears in the Payment
   Element. Prefer methods that complete immediately. With delayed methods (bank debits), the
   success page stays on "pending" until the payment clears, and the email arrives when it does.
3. **Apple Pay.** Register the site's domain under Settings → Payment method domains.
4. **Public details.** Set a statement descriptor such as `WAXSEAL`, a support email and the
   site URL.
5. **Webhook endpoint.** In Developers → Webhooks → Add endpoint:
   - **URL:** `https://<service host>/api/stripe/webhook`, for example
     `https://waxseal-license.<your-subdomain>.workers.dev/api/stripe/webhook`.
   - **Events:** `payment_intent.succeeded` and `charge.refunded`. No others are needed. The
     service acknowledges and ignores any other event.
   - **API version:** the current one. The service reads only long-stable fields.
   - Copy the signing secret (`whsec_…`) into `STRIPE_WEBHOOK_SECRET`.

### Products, prices and receipts

- Prices come from `PRICE_CENTS`, `REGULAR_PRICE_CENTS` and `LAUNCH_PRICING`. **No Price object
  is required, and none is used.**
- For reporting, you can create a Product named "Waxseal" in the Product catalog. Stripe does
  not link a bare PaymentIntent to a Product, though, so reports should filter on what the
  service attaches to each payment:
  - description `Waxseal license, version 1 (one person, up to 3 computers)`;
  - metadata `product=waxseal`, `email` and `name`.
- To end launch pricing, set `LAUNCH_PRICING=false` and redeploy. Checkouts started at the
  launch price before the switch still earn a license, because the service accepts any amount
  at or above the lower configured price.
- Every PaymentIntent carries `receipt_email`, so in live mode Stripe also sends its own receipt.

### Going live

Activate the Stripe account, then repeat the steps above in live mode:

- live publishable and secret keys (a restricted `rk_live_…` is recommended);
- a live webhook endpoint, which has its own `whsec_…`;
- the production signing key ([§5](#5-license-signing-key-production)).

The service refuses mixed-mode keys, and it refuses to sign live-mode licenses with the
development key.

### Trying the flow against your Stripe test account locally

Run `stripe listen` to forward webhooks to the local server; it prints the `whsec_…` to put in
`service/.env.local`:

```sh
stripe listen --forward-to localhost:4201/api/stripe/webhook --events payment_intent.succeeded,charge.refunded
```

Then buy on the local site with test card `4242 4242 4242 4242`. Note that
`stripe trigger payment_intent.succeeded` creates a payment without Waxseal metadata. The
service acknowledges such a payment and does not issue a license for it.

## 4. The buy, success and recover pages

The pages call the service directly from the browser, so their origin must be listed in
`ALLOWED_ORIGINS`. All errors are JSON `{error, message}`, and `message` is fit to show to the
buyer.

**Buy page.** It uses the deferred-intent Payment Element: the PaymentIntent is created on
submit, after the buyer has entered an email.

```js
const API = "https://<service host>";                 // site config: apiBase
const cfg = await fetch(`${API}/api/config`).then((r) => r.json());
const stripe = Stripe(cfg.publishableKey);
const elements = stripe.elements({ mode: "payment", amount: cfg.priceCents, currency: cfg.currency /*, appearance */ });
elements.create("payment").mount("#payment-element");
const idempotencyKey = crypto.randomUUID();            // once per page load

form.addEventListener("submit", async (event) => {
  event.preventDefault();
  const { error: invalid } = await elements.submit();  // validates the Payment Element first
  if (invalid) return show(invalid.message);
  const res = await fetch(`${API}/api/checkout`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ email: emailInput.value, name: nameInput.value, idempotencyKey }),
  });
  const checkout = await res.json();
  if (!res.ok) return show(checkout.message);
  const { error } = await stripe.confirmPayment({
    elements,
    clientSecret: checkout.clientSecret,
    confirmParams: { return_url: `${SITE_URL}/success/` },
  });
  if (error) show(error.message);                      // otherwise Stripe redirects
});
```

- Show "Test mode" whenever `cfg.testMode` is true.
- The name is optional and limited to 80 characters. It appears in the license as "Licensed to".
- Keep the same `idempotencyKey` when a request times out or the network drops, so a
  double submit does not create a second PaymentIntent. After an error response, make a new
  key: Stripe remembers the outcome of the first request made with a key, errors included.

**Success page.**

1. Read `payment_intent`, `payment_intent_client_secret` and `redirect_status` from the query
   string, then call `history.replaceState` so the secret does not stay in browser history.
2. If `redirect_status` is `failed`, say so and link back to the buy page.
3. Otherwise poll `/api/license?payment_intent=…&client_secret=…` every 2 seconds:
   - `{"status":"pending"}`: keep polling. After about two minutes, say the key will arrive by
     email.
   - `{"status":"ready","licenseKey","activationUrl","email"}`: show the key (IBM Plex Mono),
     a **Copy** button, and an **Open in Waxseal** link to `activationUrl`.
   - `403`/`404`: the link is wrong.
   - `422`: the payment could not be matched to a license. Ask the buyer to contact support
     with the order reference.

**Recover page.** POST `{email}` to `/api/recover`. The answer is always `{"ok":true}`, so
always show the same sentence, for example: "If licenses were bought with that address, they
are on their way."

## 5. License signing key (production)

The app embeds the public key and the service holds the private seed. Keep the dev key
(`.dev-keys/`, public half in `crates/waxseal-core/keys/license-dev.pub`) for development
only. Live mode refuses it.

1. **Generate the key** on a trusted machine, from the repo root:

   ```sh
   cargo xtask keygen license --out-dir .secrets
   ```

   This writes `.secrets/license-signing.seed` (mode 0600; `/.secrets` is gitignored) and prints
   the public key. It refuses to overwrite an existing seed.
2. **Store it in two places:**
   - The host's secret store: `cd service && npx wrangler secret put LICENSE_SIGNING_KEY < ../.secrets/license-signing.seed`.
     On other hosts, use their secret or environment settings.
   - A password manager: a secure note named "Waxseal license signing key (Ed25519 seed,
     base64url)", holding the seed and the public key. This is the backup of record.
3. **Delete the local file**, `.secrets/license-signing.seed`. Never commit it, paste it into
   chat or tickets, or put it in `wrangler.toml`.
4. **Build the app with the public key.** Release builds take it from the environment:
   `WAXSEAL_LICENSE_PUBKEY=<public key> cargo build --release` (in CI, a repository variable;
   the public key is not secret). Before launch, activate a live-mode license in a release build.
5. **Support tools:**
   - `cargo xtask pubkey --key <seed file>` prints the public key for a seed.
   - `cargo xtask mint-license --key <seed file> --email … [--name …] [--lid …] [--iat …]`
     mints a key by hand. Given the same `lid` and `iat`, it produces exactly the key the
     service issues. This was checked byte for byte against the dev key.

**Never pair the production key with Stripe test keys on a reachable deployment.** Anyone with a
test card number could then obtain working licenses. In test mode, the service logs a warning
when it signs with any key other than the dev key.

**If the seed leaks,** generate a new pair, install it in the service, and ship app builds with
the new public key. Licenses already issued cannot be revoked: builds that trust the old key
keep accepting them. Also see [open questions](#12-open-questions) on trusting more than one key.

## 6. Email provider

Set `EMAIL_PROVIDER`, `EMAIL_FROM` and `EMAIL_API_KEY`. Both providers are called over plain
HTTPS. The service sends two emails, each with a text and an HTML part:

- **"Your Waxseal license"**: the key, the deep link, and links to download, recover and
  refunds.
- **"Your Waxseal license key(s)"**: the recovery email.

- **Resend**:
  1. Add the sending domain and publish the SPF and DKIM DNS records it lists. Add DMARC too.
  2. Create an API key with sending access, restricted to that domain.
  3. Set `EMAIL_PROVIDER=resend`, `EMAIL_FROM="Waxseal <licenses@your-domain>"` and
     `EMAIL_API_KEY=re_…`.

  The license email carries an `Idempotency-Key` per PaymentIntent, so Resend drops an
  accidental duplicate.
- **Postmark**:
  1. Create a Server, then verify a sender signature or domain (DKIM and Return-Path).
  2. Use the Server API token as `EMAIL_API_KEY`, and set `EMAIL_PROVIDER=postmark`. Emails go
     to the transactional `outbound` stream. New Postmark accounts must be approved before they
     can send to outside addresses.
- **log** is the default. It prints the email, license key included, to the service logs and
  sends nothing. Use it for development only; in live mode it also logs a warning.

Use a `From` address that someone reads. Buyers will reply to it about refunds and lost keys.

## 7. Deploy: Cloudflare Workers

This is the recommended host. The Worker uses Web APIs only (no `nodejs_compat`), stores
licenses in Workers KV, and sends recovery emails after responding via `ctx.waitUntil`. It
rate-limits recovery by `CF-Connecting-IP`.

**One-time setup** (Cloudflare account and Node installed):

```sh
cd service
npm install
cp wrangler.toml.example wrangler.toml          # gitignored; holds your ids
npx wrangler login
npx wrangler kv namespace create LICENSES       # paste the printed id into wrangler.toml
# edit [vars] in wrangler.toml: STRIPE_PUBLISHABLE_KEY, SITE_URL, ALLOWED_ORIGINS, EMAIL_*
npx wrangler secret put STRIPE_SECRET_KEY
npx wrangler secret put LICENSE_SIGNING_KEY < ../.secrets/license-signing.seed
npx wrangler secret put EMAIL_API_KEY
```

The first `wrangler secret put` offers to create the Worker if it does not exist yet; answer
yes. Once you have the Worker's URL (`https://waxseal-license.<subdomain>.workers.dev`),
create the Stripe webhook endpoint ([§3](#3-stripe-setup)), then:

```sh
npx wrangler secret put STRIPE_WEBHOOK_SECRET
```

Until that secret is set, the webhook answers 503, and Stripe retries.

**Deploy** (every time; secrets and KV data persist across deploys):

```sh
npx wrangler deploy
```

**Smoke test.** `curl https://<host>/api/health` should return `{"ok":true}`. Then check
`curl -H 'Origin: <site origin>' https://<host>/api/config`. Run `npx wrangler tail` to watch
the logs live; Workers Logs are also on in the dashboard (`[observability]`).

**Notes:**

- **Custom domain.** Use `routes = [{ pattern = "license.example.com", custom_domain = true }]`.
- **Test and live side by side.** Deploy a second Worker (`--name waxseal-license-test`) with
  its own KV namespace and its own secrets.
- **Rate limiting.** The service limits `/api/recover` only. Add a Cloudflare WAF rate-limiting
  rule on `/api/*`, for example a few dozen requests per minute per IP. That keeps abuse of
  `/api/checkout` and `/api/license` away from your Stripe API rate limits.
- **KV cost.** Each purchase writes about 3 KV keys, and each recovery request about 2. The
  Workers Free plan allows only a small number of KV writes per day, so check the current
  limits before launch.

## 8. Other hosts

A host adapter passes the request, the environment variables, and a `deps` object to
`handle(request, env, deps)`:

- `deps.store` with `get(key)` and `put(key, value, { ttlSeconds })` (required);
- `deps.clientIp` (optional, for recovery rate limits);
- `deps.waitUntil` (optional).

Without `waitUntil`, recovery work is awaited before responding, which is correct but slower.

- **Deno Deploy.** Deno runs the TypeScript sources as they are. Add an entry file that serves
  the handler with a Deno KV store:

  ```ts
  import { handle } from "./service/src/handler.ts";
  const kv = await Deno.openKv();
  const store = {
    get: async (key: string) => (await kv.get<string>(["waxseal", key])).value ?? null,
    put: async (key: string, value: string, o?: { ttlSeconds?: number }) => {
      await kv.set(["waxseal", key], value, o?.ttlSeconds ? { expireIn: o.ttlSeconds * 1000 } : undefined);
    },
  };
  Deno.serve((request, info) =>
    handle(request, Deno.env.toObject(), { store, clientIp: info.remoteAddr.hostname }));
  ```

  Set the variables in the project's settings.
- **Vercel or Netlify functions.** These hosts have no KV binding. Write a Store adapter (about
  15 lines) over a hosted key-value store's REST API, such as Upstash Redis, Vercel's
  marketplace KV or Netlify Blobs. Expiry is optional: the rate-limit keys contain the hour, so
  stale counters are only clutter.
  - Vercel: route `/api/*` to one function that calls `handle`. Use `x-real-ip` as `clientIp`,
    and `waitUntil` from `@vercel/functions`.
  - Netlify Edge Functions: export `config = { path: "/api/*" }` and use `context.ip` and
    `context.waitUntil`.

  Check each platform's current function signature.
- **A plain Node server.**
  1. Run `npm start` in `service/` on a small VM, behind a TLS reverse proxy (for example
     Caddy: `reverse_proxy 127.0.0.1:4201`).
  2. Provide the variables through the service manager, for example a systemd `EnvironmentFile`
     with mode 0600.
  3. Point `DATA_DIR` at persistent disk and back it up; it is the license database. Run a
     single process only.
  4. Set `TRUST_PROXY=true` so that rate limits see real client IPs.

## 9. Refunds

The policy is refunds within 14 days, no questions asked. The draft policy is the site's
`/refund/` page.

- **To refund:** in the Stripe Dashboard, open Payments, select the payment, and choose Refund.
  Nothing else is needed.
- **What the service does:** Stripe sends `charge.refunded`, and the service records the refund
  under `refund:<payment_intent>` (amount, whether it is full, the event id). A late,
  out-of-order event for a smaller amount does not overwrite a larger one.
- **The license keeps working.** Activation happens offline, so keys cannot be revoked; this is
  by design. `/api/recover` stops re-sending fully refunded licenses.
- **Disputes (chargebacks)** are not automated. Respond to them in the Dashboard. Stripe does not
  return its processing fee on refunds.

## 10. Operations

- **Logs.** Lines look like `[waxseal] info|warn|error: <message> {fields}`. Fields carry
  PaymentIntent ids, license ids and reasons. They never carry keys, client secrets or Stripe
  secrets.
- **Failed webhooks.** In Stripe, open Developers → Webhooks, select the endpoint, and you see
  each delivery. A `500 email_failed` means the license is stored but the email did not go out.
  Stripe redelivers for up to three days. Fix the email settings, and the next redelivery (or
  "Resend" in the Dashboard) sends it. Because issuance is idempotent, resending any event is
  always safe.
- **A buyer lost their key.** Point them to `/recover/`. To look a license up by hand, use:
  `npx wrangler kv key get "pi:<payment_intent id>" --binding LICENSES --remote`.
- **What is stored, per payment:**

  | Key | Contents |
  | --- | --- |
  | `pi:<id>` | email, name, license id and key, amount, currency, mode, timestamps |
  | `emailed:<id>` | when the license email went out, and the provider's message id |
  | `refund:<id>` | refund details, if any |
  | `email:<sha256(email)>` | the payments made with that address |
  | `rl:…` | rate-limit counters (contain hashes; expire) |

  No card data is stored; Stripe holds it. To erase a buyer's data, delete their `pi:`,
  `emailed:`, `refund:` and `email:` keys with `npx wrangler kv key delete … --remote`, and
  handle the Stripe side in the Dashboard.
- **Consistency.** KV is eventually consistent; writes can take about a minute to reach every
  location. The worst case for two simultaneous paths is one duplicate license email carrying
  the same key.

## 11. Go-live checklist

- [ ] Production signing key generated, stored in the host's secrets and a password manager, local file deleted.
- [ ] App release built with `WAXSEAL_LICENSE_PUBKEY` set to the production public key, and a live-mode license activated in it.
- [ ] Live Stripe keys (restricted secret key), a live webhook endpoint with the two events, and its `whsec_…` set.
- [ ] `SITE_URL` and `ALLOWED_ORIGINS` set to the real site. `EMAIL_PROVIDER` set to `resend` or `postmark`, with a verified domain and a read `From` address.
- [ ] Payment methods chosen, statement descriptor set, Apple Pay domain registered.
- [ ] Refund policy published at `/refund/`.
- [ ] Rate-limiting rule on `/api/*`.
- [ ] One live purchase with a real card, the email received, the key activated, then refunded.
- [ ] Tax position decided (below).

## 12. Open questions

- **Sales tax and VAT are not collected.** Selling a digital product to buyers abroad can create
  VAT or GST obligations (for example in the EU, UK and Australia), and some US states tax
  software. The options are Stripe Tax, which with PaymentIntents needs its Tax Calculation API
  (not implemented here), or selling through a merchant of record. This needs a decision before
  going live.
- **Key rotation.** The app embeds one public key. If it accepted a short list, the signing key
  could be rotated without stranding licenses that are already issued.
- **Failed payments on the success page.** `/api/license` answers `pending` for every
  PaymentIntent status other than `succeeded`, as the spec defines. The success page should use
  Stripe's `redirect_status` to tell the buyer about failures.
