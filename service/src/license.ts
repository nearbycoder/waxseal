/**
 * Waxseal license keys, format v1 (docs/spec/license-and-payments.md):
 *
 *   WAX1-<base64url(payload_bytes || ed25519_signature)>
 *
 * The signature covers b"waxseal-license-v1\n" || payload_bytes. Ed25519 is deterministic, so the
 * same seed and payload always produce the same key. The desktop app verifies keys offline.
 */
import {
  base64urlDecode,
  base64urlEncode,
  concatBytes,
  hexDecode,
  sha256,
  utf8DecodeStrict,
  utf8Encode,
} from "./encoding.ts";
import { isRecord } from "./log.ts";

export const LICENSE_PREFIX = "WAX1-";
export const LICENSE_SIGNING_CONTEXT = "waxseal-license-v1\n";
export const LICENSE_MAX_CHARS = 2048;
export const PRODUCT_ID = "waxseal";
export const PRODUCT_NAME = "Waxseal";
export const LICENSE_MAJOR = 1;
export const LICENSE_EDITION = "standard";
export const ACTIVATION_URL_PREFIX = "waxseal://activate?key=";

const SIGNATURE_BYTES = 64;
const SEED_BYTES = 32;
const CROCKFORD = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const LICENSE_ID_PATTERN = /^lic_[0-9A-HJKMNP-TV-Z]{16}$/;
// RFC 8410 PKCS#8 wrapper for a raw 32-byte Ed25519 seed; WebCrypto has no "raw private" import.
const ED25519_PKCS8_PREFIX = hexDecode("302e020100300506032b657004220420")!;

/**
 * Public halves of keys that must never sign live-mode licenses: the repo's development key
 * (crates/waxseal-core/keys/license-dev.pub) and the spec's published test-vector key.
 */
export const NON_PRODUCTION_PUBLIC_KEYS: ReadonlySet<string> = new Set([
  "LLzwEnsV-BtYh9CvailrM7wX_2A_JF-63OGfDYcrZyM",
  "ebVWLo_mVPlAeLES6KmLp5AfhTrmlb7X4OORC60ElmQ",
]);

export interface LicensePayload {
  v: number;
  lid: string;
  prd: string;
  maj: number;
  em: string;
  nm: string;
  iat: number;
  ed: string;
}

/** Compact JSON with exactly the format's keys, in the format's order. */
export function licensePayloadJson(payload: LicensePayload): string {
  const { v, lid, prd, maj, em, nm, iat, ed } = payload;
  return JSON.stringify({ v, lid, prd, maj, em, nm, iat, ed });
}

/** Returns the 32-byte seed, or null when the value is not base64url of exactly 32 bytes. */
export function decodeSigningSeed(seedB64url: string): Uint8Array<ArrayBuffer> | null {
  const seed = base64urlDecode(seedB64url.trim());
  return seed && seed.length === SEED_BYTES ? seed : null;
}

export interface LicenseSigner {
  /** base64url of the 32-byte Ed25519 public key (what the app embeds). */
  readonly publicKey: string;
  sign(payload: LicensePayload): Promise<string>;
  /** Signs exact payload bytes; used to check the cross-language test vector. */
  signPayloadJson(payloadJson: string): Promise<string>;
}

export async function createLicenseSigner(seedB64url: string): Promise<LicenseSigner> {
  const seed = decodeSigningSeed(seedB64url);
  if (!seed) throw new Error("license signing key must be base64url of a 32-byte Ed25519 seed");
  const pkcs8 = concatBytes(ED25519_PKCS8_PREFIX, seed);
  seed.fill(0);
  // Import once as extractable only to read the public half, then keep a non-extractable key.
  const exportable = await crypto.subtle.importKey("pkcs8", pkcs8, { name: "Ed25519" }, true, ["sign"]);
  const jwk = await crypto.subtle.exportKey("jwk", exportable);
  const key = await crypto.subtle.importKey("pkcs8", pkcs8, { name: "Ed25519" }, false, ["sign"]);
  pkcs8.fill(0);
  if (typeof jwk.x !== "string") throw new Error("could not derive the license public key");
  const context = utf8Encode(LICENSE_SIGNING_CONTEXT);

  async function signPayloadJson(payloadJson: string): Promise<string> {
    const payloadBytes = utf8Encode(payloadJson);
    const signature = await crypto.subtle.sign({ name: "Ed25519" }, key, concatBytes(context, payloadBytes));
    return LICENSE_PREFIX + base64urlEncode(concatBytes(payloadBytes, new Uint8Array(signature)));
  }

  return {
    publicKey: jwk.x,
    signPayloadJson,
    sign: (payload) => signPayloadJson(licensePayloadJson(payload)),
  };
}

export async function importLicensePublicKey(publicKeyB64url: string): Promise<CryptoKey> {
  const raw = base64urlDecode(publicKeyB64url.trim());
  if (!raw || raw.length !== 32) throw new Error("license public key must be base64url of 32 bytes");
  return crypto.subtle.importKey("raw", raw, { name: "Ed25519" }, false, ["verify"]);
}

/** Trim, then drop ASCII whitespace inside the key (mail clients wrap long keys). */
export function normalizeLicenseKey(input: string): string {
  return input.trim().replace(/[\t\n\f\r ]+/g, "");
}

export type LicenseCheck = { ok: true; payload: LicensePayload } | { ok: false; reason: string };

/**
 * Parses and verifies a license key the way the spec tells the app to. The service itself never
 * needs this at runtime; tests and the e2e script use it to check what the service issues.
 */
export async function verifyLicenseKey(input: string, publicKey: CryptoKey | string): Promise<LicenseCheck> {
  const fail = (reason: string): LicenseCheck => ({ ok: false, reason });
  if (input.length > 16 * LICENSE_MAX_CHARS) return fail("too long");
  const key = normalizeLicenseKey(input);
  if (key.length > LICENSE_MAX_CHARS) return fail("too long");
  if (key.slice(0, LICENSE_PREFIX.length).toUpperCase() !== LICENSE_PREFIX) return fail("missing WAX1- prefix");
  const blob = base64urlDecode(key.slice(LICENSE_PREFIX.length));
  if (!blob) return fail("not base64url");
  if (blob.length <= SIGNATURE_BYTES) return fail("too short");
  const payloadBytes = blob.subarray(0, blob.length - SIGNATURE_BYTES);
  const signature = blob.subarray(blob.length - SIGNATURE_BYTES);
  const verifyKey = typeof publicKey === "string" ? await importLicensePublicKey(publicKey) : publicKey;
  const message = concatBytes(utf8Encode(LICENSE_SIGNING_CONTEXT), payloadBytes);
  if (!(await crypto.subtle.verify({ name: "Ed25519" }, verifyKey, signature, message))) return fail("bad signature");
  const text = utf8DecodeStrict(payloadBytes);
  if (text === null) return fail("payload is not UTF-8");
  let data: unknown;
  try {
    data = JSON.parse(text);
  } catch {
    return fail("payload is not JSON");
  }
  if (!isRecord(data)) return fail("payload is not an object");
  if (data.v !== 1) return fail("unsupported format version");
  if (data.prd !== PRODUCT_ID) return fail("not a Waxseal license");
  const { lid, maj, em, nm, iat, ed } = data;
  if (
    typeof lid !== "string" ||
    !Number.isSafeInteger(maj) ||
    typeof em !== "string" ||
    typeof nm !== "string" ||
    !Number.isSafeInteger(iat) ||
    typeof ed !== "string"
  ) {
    return fail("malformed payload");
  }
  return { ok: true, payload: { v: 1, lid, prd: PRODUCT_ID, maj: maj as number, em, nm, iat: iat as number, ed } };
}

function crockford(bytes: Uint8Array): string {
  let out = "";
  for (const byte of bytes) out += CROCKFORD.charAt(byte & 31);
  return out;
}

/**
 * The license id for a PaymentIntent. Derived, not random, so that every path that issues a
 * license for the same payment (webhook, success page, retries, concurrent isolates) signs the
 * same payload and therefore produces the same key.
 */
export async function licenseIdForPaymentIntent(paymentIntentId: string): Promise<string> {
  const digest = await sha256(`waxseal-license-id-v1\n${paymentIntentId}`);
  return `lic_${crockford(digest.subarray(0, 16))}`;
}

export function randomLicenseId(): string {
  return `lic_${crockford(crypto.getRandomValues(new Uint8Array(16)))}`;
}

export function isLicenseId(value: string): boolean {
  return LICENSE_ID_PATTERN.test(value);
}

/** `waxseal://activate?key=<percent-encoded license key>` */
export function activationUrl(licenseKey: string): string {
  return ACTIVATION_URL_PREFIX + encodeURIComponent(licenseKey);
}
