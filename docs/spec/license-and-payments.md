# Licensing and payments contract

This is the single source of truth shared by the desktop app (`crates/waxseal-core/src/license`),
the checkout/license service (`service/`) and the marketing site (`site/`). Change it here first.

## Product and pricing

| | |
| --- | --- |
| Product id | `waxseal` |
| Display name | Waxseal |
| Major version sold | `1` (all 1.x updates included) |
| Launch price | US$79.00 (`7900` cents) |
| Regular price | US$99.00 (`9900` cents), shown crossed out while launch pricing is on |
| Currency | `usd` |
| Trial | 14 days, every feature |
| After the trial | Library stays readable: open, search, export. Recording new meetings needs a license. |
| Refund | 14 days, no questions asked (draft policy, `site/` → `/refund/`) |
| Seats | One person, up to 3 of their own computers (honor system; activation is offline) |

## License key format (v1)

```
WAX1-<base64url(payload_bytes || signature)>
```

- `payload_bytes`: UTF-8 compact JSON with exactly these keys, in this order:
  ```json
  {"v":1,"lid":"lic_7Q2M9X4K1B8D3F6H","prd":"waxseal","maj":1,"em":"jane@example.com","nm":"Jane Doe","iat":1764460800,"ed":"standard"}
  ```
  - `v` — format version, always `1`.
  - `lid` — license id: `lic_` + 16 chars of Crockford base32 (uppercase, no I/L/O/U).
  - `prd` — `"waxseal"`.
  - `maj` — major version the license unlocks (`1`). The app accepts `maj >= APP_MAJOR`.
  - `em` — buyer email, lowercased and trimmed.
  - `nm` — buyer name, may be `""`. At most 80 chars.
  - `iat` — issue time, Unix seconds.
  - `ed` — edition, `"standard"`.
- `signature`: 64-byte Ed25519 signature over `b"waxseal-license-v1\n" || payload_bytes`
  (the prefix is domain separation; it is not part of the key).
- base64url uses the URL-safe alphabet **without padding**.
- Parsers must: trim, remove all ASCII whitespace inside the key (emails wrap long keys),
  accept the `WAX1-` prefix case-insensitively, reject anything over 2048 chars, split the last
  64 bytes as the signature, verify, then parse JSON and check `v == 1`, `prd == "waxseal"`.
- The app verifies **offline** with an embedded 32-byte public key. No server is contacted.

### Keys

| Key | Where | Format |
| --- | --- | --- |
| License signing private key | service secret `LICENSE_SIGNING_KEY` | base64url of the 32-byte Ed25519 seed |
| License public key | baked into the app at build time (`WAXSEAL_LICENSE_PUBKEY`) | base64url of the 32-byte public key |
| Dev/test keypair | `.dev-keys/` (gitignored), public half in `crates/waxseal-core/keys/license-dev.pub` | as above |

`cargo xtask keygen license` creates a keypair. Never commit a private key.

## Deep link

```
waxseal://activate?key=<percent-encoded license key>
```

The app registers the `waxseal` URL scheme on all three platforms. On receiving the link it shows
the Activate dialog prefilled and verified; the user confirms (no silent activation).

## Service HTTP API

All JSON. CORS: only origins in `ALLOWED_ORIGINS` (comma-separated). Base path `/api`.

| Method & path | Request | Response |
| --- | --- | --- |
| `GET /api/health` | — | `{"ok":true}` |
| `GET /api/config` | — | `{"publishableKey","currency","priceCents","regularPriceCents","launchPricing","testMode","productName"}` |
| `POST /api/checkout` | `{"email","name"?,"idempotencyKey"?}` | `{"clientSecret","paymentIntentId","amount","currency"}` |
| `POST /api/stripe/webhook` | raw Stripe event, `Stripe-Signature` header | `{"received":true}` (400 on bad signature) |
| `GET /api/license?payment_intent=pi_…&client_secret=…` | — | `{"status":"ready","licenseKey","activationUrl","email"}` or `{"status":"pending"}` (404/403 on mismatch) |
| `POST /api/recover` | `{"email"}` | always `{"ok":true}` (no account enumeration); rate limited |

Flow:

1. The buy page calls `/api/config`, renders Stripe's **Payment Element** (custom page, not
   Stripe-hosted), and on submit calls `/api/checkout` then `stripe.confirmPayment` with
   `return_url = <site>/success/`.
2. Stripe sends `payment_intent.succeeded` to `/api/stripe/webhook`. The service verifies the
   signature (HMAC-SHA256, `t=` timestamp tolerance 300 s, constant-time compare), checks amount
   and currency, issues the license (idempotent per PaymentIntent), stores it, and emails it.
3. The success page polls `/api/license` with the `payment_intent` and
   `payment_intent_client_secret` Stripe appended to the return URL. The service retrieves the
   PaymentIntent from Stripe, requires `client_secret` to match and `status == "succeeded"`,
   then returns the license (issuing it on demand if the webhook hasn't landed yet — same
   idempotent path).
4. The page shows the key, a **Copy** button and an **Open in Waxseal** button linking to the
   deep link above.
5. `/recover` posts an email; if licenses exist for it they are re-sent by email.

### Service environment

| Variable | Meaning |
| --- | --- |
| `STRIPE_SECRET_KEY` | `sk_test_…` / `sk_live_…` |
| `STRIPE_PUBLISHABLE_KEY` | `pk_test_…` / `pk_live_…` |
| `STRIPE_WEBHOOK_SECRET` | `whsec_…` |
| `STRIPE_API_BASE` | default `https://api.stripe.com`; `http://localhost:4210` for stripe-mock |
| `LICENSE_SIGNING_KEY` | base64url Ed25519 seed |
| `PRICE_CENTS` / `REGULAR_PRICE_CENTS` | `7900` / `9900` |
| `LAUNCH_PRICING` | `true` charges `PRICE_CENTS`; `false` charges `REGULAR_PRICE_CENTS` |
| `CURRENCY` | `usd` |
| `SITE_URL` | e.g. `https://nearbycoder.github.io/waxseal-site` |
| `ALLOWED_ORIGINS` | comma-separated origins for CORS |
| `EMAIL_PROVIDER` | `log` (default), `resend`, `postmark` — pluggable |
| `EMAIL_FROM` / `EMAIL_API_KEY` | sender and provider key |
| storage binding `LICENSES` | KV namespace (Cloudflare KV, or the in-memory/file store adapters) |

## Local ports (this machine)

| Port | What |
| --- | --- |
| 4200 | marketing site dev server |
| 4201 | license service dev server |
| 4210 / 4211 | stripe-mock HTTP / HTTPS |
