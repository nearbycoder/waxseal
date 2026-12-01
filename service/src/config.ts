/**
 * Environment → validated configuration. Names and meanings follow the "Service environment"
 * table in docs/spec/license-and-payments.md. Problems are collected per variable (names only,
 * never values) and surface as 503 "not_configured" from the endpoints that need them.
 */
import { decodeSigningSeed } from "./license.ts";
import type { KVNamespaceLike } from "./store.ts";

export const ENV_KEYS = [
  "STRIPE_SECRET_KEY",
  "STRIPE_PUBLISHABLE_KEY",
  "STRIPE_WEBHOOK_SECRET",
  "STRIPE_API_BASE",
  "LICENSE_SIGNING_KEY",
  "PRICE_CENTS",
  "REGULAR_PRICE_CENTS",
  "LAUNCH_PRICING",
  "CURRENCY",
  "SITE_URL",
  "ALLOWED_ORIGINS",
  "EMAIL_PROVIDER",
  "EMAIL_FROM",
  "EMAIL_API_KEY",
] as const;

export type EnvKey = (typeof ENV_KEYS)[number];

/** What the host passes as `env`: string vars/secrets plus the `LICENSES` storage binding. */
export type Env = { [K in EnvKey]?: string } & { LICENSES?: KVNamespaceLike };

export type ConfigKey = EnvKey | "LICENSES";

export const EMAIL_PROVIDERS = ["log", "resend", "postmark"] as const;
export type EmailProviderName = (typeof EMAIL_PROVIDERS)[number];

export const DEFAULT_STRIPE_API_BASE = "https://api.stripe.com";
export const DEFAULT_PRICE_CENTS = 7900;
export const DEFAULT_REGULAR_PRICE_CENTS = 9900;
export const DEFAULT_CURRENCY = "usd";
/** Used for email links in test mode when SITE_URL is unset (the local marketing-site port). */
export const DEV_SITE_URL = "http://localhost:4200";

export interface Config {
  /** True unless the Stripe keys are live-mode keys. */
  testMode: boolean;
  stripeSecretKey: string | undefined;
  stripePublishableKey: string | undefined;
  stripeWebhookSecret: string | undefined;
  stripeApiBase: string;
  licenseSigningKey: string | undefined;
  /** PRICE_CENTS: the launch price. */
  launchPriceCents: number;
  regularPriceCents: number;
  launchPricing: boolean;
  /** What /api/checkout charges now: PRICE_CENTS while LAUNCH_PRICING is on, else REGULAR_PRICE_CENTS. */
  priceCents: number;
  /**
   * The lowest amount a PaymentIntent may have and still earn a license: the lower of the two
   * configured prices, so a purchase started just before launch pricing ends still qualifies.
   */
  minimumAcceptedCents: number;
  currency: string;
  siteUrl: string | undefined;
  allowedOrigins: ReadonlySet<string>;
  emailProvider: EmailProviderName;
  emailFrom: string | undefined;
  emailApiKey: string | undefined;
  problems: ReadonlyMap<ConfigKey, string>;
}

export class ConfigError extends Error {
  readonly variables: readonly ConfigKey[];

  constructor(variables: readonly ConfigKey[], detail?: string) {
    super(`not configured: ${variables.join(", ")}${detail ? ` (${detail})` : ""}`);
    this.name = "ConfigError";
    this.variables = variables;
  }
}

export function loadConfig(env: Env): Config {
  const problems = new Map<ConfigKey, string>();
  const read = (key: EnvKey): string | undefined => {
    const value = env[key];
    return typeof value === "string" && value.trim() !== "" ? value.trim() : undefined;
  };

  // Stripe keys and mode.
  const stripeSecretKey = read("STRIPE_SECRET_KEY");
  const stripePublishableKey = read("STRIPE_PUBLISHABLE_KEY");
  const secretLive = stripeSecretKey ? /^(sk|rk)_live_/.test(stripeSecretKey) : undefined;
  if (stripeSecretKey && !/^(sk|rk)_(test|live)_/.test(stripeSecretKey)) {
    problems.set("STRIPE_SECRET_KEY", "must start with sk_test_, sk_live_, rk_test_ or rk_live_");
  }
  const publishableLive = stripePublishableKey ? stripePublishableKey.startsWith("pk_live_") : undefined;
  if (stripePublishableKey && !/^pk_(test|live)_/.test(stripePublishableKey)) {
    problems.set("STRIPE_PUBLISHABLE_KEY", "must start with pk_test_ or pk_live_");
  } else if (secretLive !== undefined && publishableLive !== undefined && secretLive !== publishableLive) {
    problems.set("STRIPE_PUBLISHABLE_KEY", "is from a different Stripe mode than STRIPE_SECRET_KEY");
  }
  const testMode = !(secretLive ?? publishableLive ?? false);

  const stripeWebhookSecret = read("STRIPE_WEBHOOK_SECRET");
  if (stripeWebhookSecret && !stripeWebhookSecret.startsWith("whsec_")) {
    problems.set("STRIPE_WEBHOOK_SECRET", "must start with whsec_");
  }

  const stripeApiBase = (read("STRIPE_API_BASE") ?? DEFAULT_STRIPE_API_BASE).replace(/\/+$/, "");
  const apiBaseUrl = parseUrl(stripeApiBase);
  if (!apiBaseUrl || (apiBaseUrl.protocol !== "https:" && apiBaseUrl.protocol !== "http:")) {
    problems.set("STRIPE_API_BASE", "must be an http(s) URL");
  } else if (!testMode && apiBaseUrl.protocol !== "https:") {
    problems.set("STRIPE_API_BASE", "must be https in live mode");
  }

  const licenseSigningKey = read("LICENSE_SIGNING_KEY");
  if (licenseSigningKey && !decodeSigningSeed(licenseSigningKey)) {
    problems.set("LICENSE_SIGNING_KEY", "must be base64url of a 32-byte Ed25519 seed");
  }

  // Pricing.
  const cents = (key: EnvKey, fallback: number): number => {
    const value = read(key);
    if (value === undefined) return fallback;
    if (!/^\d{1,8}$/.test(value) || Number(value) < 50) {
      problems.set(key, "must be a whole number of cents, at least 50");
      return fallback;
    }
    return Number(value);
  };
  const launchPriceCents = cents("PRICE_CENTS", DEFAULT_PRICE_CENTS);
  const regularPriceCents = cents("REGULAR_PRICE_CENTS", DEFAULT_REGULAR_PRICE_CENTS);
  const launchPricingRaw = read("LAUNCH_PRICING")?.toLowerCase();
  let launchPricing = true;
  if (launchPricingRaw !== undefined) {
    if (["true", "1", "yes", "on"].includes(launchPricingRaw)) launchPricing = true;
    else if (["false", "0", "no", "off"].includes(launchPricingRaw)) launchPricing = false;
    else problems.set("LAUNCH_PRICING", "must be true or false");
  }
  const currency = (read("CURRENCY") ?? DEFAULT_CURRENCY).toLowerCase();
  if (!/^[a-z]{3}$/.test(currency)) problems.set("CURRENCY", "must be a three-letter ISO currency code");

  // Links and CORS.
  let siteUrl = read("SITE_URL")?.replace(/\/+$/, "");
  if (siteUrl !== undefined) {
    const parsed = parseUrl(siteUrl);
    if (!parsed || (parsed.protocol !== "https:" && parsed.protocol !== "http:")) {
      problems.set("SITE_URL", "must be an http(s) URL");
      siteUrl = undefined;
    }
  } else if (testMode) {
    siteUrl = DEV_SITE_URL;
  } else {
    problems.set("SITE_URL", "is required in live mode (email links point to it)");
  }

  const allowedOrigins = new Set<string>();
  for (const entry of (read("ALLOWED_ORIGINS") ?? "").split(",")) {
    const value = entry.trim();
    if (value === "") continue;
    const parsed = parseUrl(value);
    if (!parsed || parsed.origin === "null") problems.set("ALLOWED_ORIGINS", `"${value}" is not an origin`);
    else allowedOrigins.add(parsed.origin);
  }

  // Email.
  const providerRaw = (read("EMAIL_PROVIDER") ?? "log").toLowerCase();
  const emailProvider = (EMAIL_PROVIDERS as readonly string[]).includes(providerRaw)
    ? (providerRaw as EmailProviderName)
    : "log";
  if (emailProvider !== providerRaw) problems.set("EMAIL_PROVIDER", `must be one of ${EMAIL_PROVIDERS.join(", ")}`);
  const emailFrom = read("EMAIL_FROM");
  const emailApiKey = read("EMAIL_API_KEY");
  if (emailProvider !== "log") {
    if (!emailFrom) problems.set("EMAIL_FROM", `is required when EMAIL_PROVIDER=${emailProvider}`);
    if (!emailApiKey) problems.set("EMAIL_API_KEY", `is required when EMAIL_PROVIDER=${emailProvider}`);
  }

  return {
    testMode,
    stripeSecretKey,
    stripePublishableKey,
    stripeWebhookSecret,
    stripeApiBase,
    licenseSigningKey,
    launchPriceCents,
    regularPriceCents,
    launchPricing,
    priceCents: launchPricing ? launchPriceCents : regularPriceCents,
    minimumAcceptedCents: Math.min(launchPriceCents, regularPriceCents),
    currency,
    siteUrl,
    allowedOrigins,
    emailProvider,
    emailFrom,
    emailApiKey,
    problems,
  };
}

/** Returns `value`, or throws ConfigError when it is missing or its variable has a problem. */
export function requireConfigured<T>(config: Config, key: ConfigKey, value: T | undefined): T {
  const problem = config.problems.get(key);
  if (problem !== undefined || value === undefined) throw new ConfigError([key], problem ?? "missing");
  return value;
}

/** Throws ConfigError if any variable that decides the amount charged is invalid. */
export function requirePricing(config: Config): void {
  const keys: ConfigKey[] = ["PRICE_CENTS", "REGULAR_PRICE_CENTS", "LAUNCH_PRICING", "CURRENCY"];
  const bad = keys.filter((key) => config.problems.has(key));
  if (bad.length > 0) throw new ConfigError(bad, "pricing is misconfigured");
}

/** Copies the known variables out of a loose string map (e.g. process.env). */
export function pickEnv(vars: Readonly<Record<string, string | undefined>>): Env {
  const env: Env = {};
  for (const key of ENV_KEYS) {
    const value = vars[key];
    if (value !== undefined) env[key] = value;
  }
  return env;
}

function parseUrl(value: string): URL | null {
  try {
    return new URL(value);
  } catch {
    return null;
  }
}
