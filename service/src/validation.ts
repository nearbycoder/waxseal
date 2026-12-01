/** Input normalization and validation shared by the API endpoints and license issuance. */

export const EMAIL_MAX_LENGTH = 254;
/** `nm` in the license payload is at most 80 characters (Unicode scalar values). */
export const NAME_MAX_CHARS = 80;

/** License `em`: lowercased and trimmed (NFC first so equal-looking addresses compare equal). */
export function normalizeEmail(input: string): string {
  return input.normalize("NFC").trim().toLowerCase();
}

// Deliberately conservative: one @, a dot in the domain, and none of the characters that matter
// to mail headers or HTML (whitespace, controls, quotes, angle brackets, separators).
const EMAIL_PATTERN =
  /^[^\s\p{Cc}@<>()[\]\\,;:"]{1,64}@[^\s\p{Cc}@<>()[\]\\,;:"]+\.[^\s\p{Cc}@<>()[\]\\,;:".]{2,}$/u;

export function isValidEmail(email: string): boolean {
  return email.length <= EMAIL_MAX_LENGTH && EMAIL_PATTERN.test(email);
}

// C0/C1 controls and the bidirectional formatting characters that can make a name display as
// something other than what it is.
const UNSAFE_NAME_CHARS = /[\p{Cc}؜‎‏‪-‮⁦-⁩]/gu;

export function cleanName(input: string): string {
  return input.normalize("NFC").replace(UNSAFE_NAME_CHARS, " ").replace(/\s+/gu, " ").trim();
}

/** Length in Unicode scalar values (what "80 chars" means for `nm`). */
export function charLength(text: string): number {
  let count = 0;
  for (const _ of text) count++;
  return count;
}

export function truncateChars(text: string, max: number): string {
  if (charLength(text) <= max) return text;
  return Array.from(text).slice(0, max).join("").trimEnd();
}

const PAYMENT_INTENT_ID = /^pi_[A-Za-z0-9]{1,255}$/;
const CLIENT_SECRET = /^pi_[A-Za-z0-9]{1,255}_secret_[A-Za-z0-9]{1,255}$/;
const IDEMPOTENCY_KEY = /^[\x21-\x7e]{1,255}$/;

export function isPaymentIntentId(value: string): boolean {
  return PAYMENT_INTENT_ID.test(value);
}

export function isClientSecret(value: string): boolean {
  return CLIENT_SECRET.test(value);
}

export function isIdempotencyKey(value: string): boolean {
  return IDEMPOTENCY_KEY.test(value);
}
