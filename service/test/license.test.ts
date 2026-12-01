import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { base64urlDecode, base64urlEncode, randomBytes } from "../src/encoding.ts";
import {
  LICENSE_PREFIX,
  activationUrl,
  createLicenseSigner,
  decodeSigningSeed,
  isLicenseId,
  licenseIdForPaymentIntent,
  licensePayloadJson,
  normalizeLicenseKey,
  randomLicenseId,
  verifyLicenseKey,
  type LicensePayload,
} from "../src/license.ts";
import { TEST_PUBLIC_KEY, TEST_SEED, VECTOR } from "./support/helpers.ts";

const payload: LicensePayload = {
  v: 1,
  lid: "lic_0123456789ABCDEF",
  prd: "waxseal",
  maj: 1,
  em: "ada@example.com",
  nm: "Ada Lovelace",
  iat: 1764460800,
  ed: "standard",
};

/** Re-encodes a key after `mutate` changes its decoded bytes. */
function tamper(key: string, mutate: (blob: Uint8Array) => void): string {
  const blob = base64urlDecode(key.slice(LICENSE_PREFIX.length))!;
  mutate(blob);
  return LICENSE_PREFIX + base64urlEncode(blob);
}

describe("cross-language test vector (docs/spec/license-test-vector.json)", () => {
  it("builds payload_json byte for byte from the payload object", () => {
    assert.equal(licensePayloadJson(VECTOR.payload as unknown as LicensePayload), VECTOR.payload_json);
  });

  it("derives the vector's public key from its seed", async () => {
    const signer = await createLicenseSigner(VECTOR.seed_b64url);
    assert.equal(signer.publicKey, VECTOR.public_key_b64url);
  });

  it("reproduces license_key exactly from seed_b64url + payload_json", async () => {
    const signer = await createLicenseSigner(VECTOR.seed_b64url);
    assert.equal(await signer.signPayloadJson(VECTOR.payload_json), VECTOR.license_key);
    assert.equal(await signer.sign(VECTOR.payload as unknown as LicensePayload), VECTOR.license_key);
  });

  it("verifies the vector's key and returns its payload", async () => {
    const result = await verifyLicenseKey(VECTOR.license_key, VECTOR.public_key_b64url);
    assert.ok(result.ok, result.ok ? "" : result.reason);
    assert.deepEqual(result.payload, VECTOR.payload);
  });
});

describe("signing", () => {
  it("is deterministic", async () => {
    const signer = await createLicenseSigner(TEST_SEED);
    assert.equal(await signer.sign(payload), await signer.sign(payload));
  });

  it("orders keys as the format requires regardless of object order", () => {
    const shuffled = { ed: "standard", iat: 1, nm: "", em: "a@b.co", maj: 1, prd: "waxseal", lid: "lic_X", v: 1 } as LicensePayload;
    assert.equal(licensePayloadJson(shuffled), '{"v":1,"lid":"lic_X","prd":"waxseal","maj":1,"em":"a@b.co","nm":"","iat":1,"ed":"standard"}');
  });

  it("round-trips names with quotes, backslashes, non-ASCII and 80 characters", async () => {
    const signer = await createLicenseSigner(TEST_SEED);
    for (const nm of ['Jane "JD" Doe', "C:\\Users\\jane", "Zoë Ångström 李小龍", "", "x".repeat(80), "é".repeat(80)]) {
      const key = await signer.sign({ ...payload, nm });
      const result = await verifyLicenseKey(key, TEST_PUBLIC_KEY);
      assert.ok(result.ok, `${nm}: ${result.ok ? "" : result.reason}`);
      assert.equal(result.payload.nm, nm);
      assert.ok(key.length <= 2048);
    }
  });

  it("keeps the largest key the service can issue under the 2048-character limit", async () => {
    const signer = await createLicenseSigner(TEST_SEED);
    // Longest accepted email (254 UTF-16 units of 3-byte characters) and an 80-character name
    // of 4-byte characters: the worst case the checkout validation allows.
    const em = `${"界".repeat(64)}@${"界".repeat(185)}.界界界`;
    assert.equal(em.length, 254);
    const key = await signer.sign({ ...payload, em, nm: "𝔚".repeat(80), iat: 9_999_999_999 });
    assert.ok(key.length < 2048, `${key.length} chars`);
    assert.ok((await verifyLicenseKey(key, TEST_PUBLIC_KEY)).ok);
  });

  it("rejects seeds that are not 32 bytes of base64url", async () => {
    assert.equal(decodeSigningSeed("AAAA"), null);
    assert.equal(decodeSigningSeed(`${TEST_SEED}=`), null);
    assert.ok(decodeSigningSeed(`  ${TEST_SEED}\n`));
    await assert.rejects(createLicenseSigner("not a seed"));
  });
});

describe("parsing and verification", () => {
  it("accepts keys wrapped and indented by mail clients", async () => {
    const key = VECTOR.license_key;
    const wrapped = `\n\t  ${key.match(/.{1,40}/g)!.join("\r\n   ")} \n`;
    assert.notEqual(wrapped, key);
    assert.equal(normalizeLicenseKey(wrapped), key);
    assert.ok((await verifyLicenseKey(wrapped, TEST_PUBLIC_KEY)).ok);
    const spaced = key.split("").join(" ");
    assert.ok((await verifyLicenseKey(spaced, TEST_PUBLIC_KEY)).ok);
  });

  it("accepts the WAX1- prefix in any case", async () => {
    const body = VECTOR.license_key.slice(LICENSE_PREFIX.length);
    for (const prefix of ["wax1-", "Wax1-", "wAX1-"]) {
      assert.ok((await verifyLicenseKey(prefix + body, TEST_PUBLIC_KEY)).ok, prefix);
    }
  });

  it("rejects a missing or different prefix", async () => {
    const body = VECTOR.license_key.slice(LICENSE_PREFIX.length);
    for (const candidate of [body, `WAX2-${body}`, `WAX1${body}`, ""]) {
      const result = await verifyLicenseKey(candidate, TEST_PUBLIC_KEY);
      assert.equal(result.ok, false, candidate.slice(0, 8));
    }
  });

  it("rejects a tampered payload", async () => {
    const changedByte = tamper(VECTOR.license_key, (blob) => {
      blob[10]! ^= 0x01;
    });
    assert.deepEqual(await verifyLicenseKey(changedByte, TEST_PUBLIC_KEY), { ok: false, reason: "bad signature" });

    // Re-pointing the email at someone else, keeping the original signature.
    const original = base64urlDecode(VECTOR.license_key.slice(LICENSE_PREFIX.length))!;
    const signature = original.subarray(original.length - 64);
    const forgedPayload = new TextEncoder().encode(VECTOR.payload_json.replace("jane@example.com", "mallory@example.com"));
    const forged = new Uint8Array([...forgedPayload, ...signature]);
    assert.deepEqual(await verifyLicenseKey(LICENSE_PREFIX + base64urlEncode(forged), TEST_PUBLIC_KEY), {
      ok: false,
      reason: "bad signature",
    });
  });

  it("rejects a tampered signature", async () => {
    const tampered = tamper(VECTOR.license_key, (blob) => {
      blob[blob.length - 1]! ^= 0x80;
    });
    assert.deepEqual(await verifyLicenseKey(tampered, TEST_PUBLIC_KEY), { ok: false, reason: "bad signature" });
  });

  it("rejects a key signed by another key", async () => {
    const other = await createLicenseSigner(base64urlEncode(new Uint8Array(32).fill(7)));
    const result = await verifyLicenseKey(await other.sign(payload), TEST_PUBLIC_KEY);
    assert.deepEqual(result, { ok: false, reason: "bad signature" });
  });

  it("rejects padding, foreign characters and non-canonical trailing bits", async () => {
    const key = VECTOR.license_key;
    assert.deepEqual(await verifyLicenseKey(`${key}=`, TEST_PUBLIC_KEY), { ok: false, reason: "not base64url" });
    assert.deepEqual(await verifyLicenseKey(`${key.slice(0, 50)}+${key.slice(51)}`, TEST_PUBLIC_KEY), {
      ok: false,
      reason: "not base64url",
    });
    // Find a name length whose key ends in a partial group, then set one of the unused bits.
    const signer = await createLicenseSigner(TEST_SEED);
    const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let checked = 0;
    for (const nm of ["", "x", "xx"]) {
      const candidate = await signer.sign({ ...payload, nm });
      const blobLength = base64urlDecode(candidate.slice(LICENSE_PREFIX.length))!.length;
      if (blobLength % 3 === 0) continue;
      const last = alphabet.indexOf(candidate.at(-1)!);
      assert.equal(last & 1, 0, "canonical encodings leave the spare bits zero");
      const noncanonical = candidate.slice(0, -1) + alphabet.charAt(last | 1);
      assert.deepEqual(await verifyLicenseKey(noncanonical, TEST_PUBLIC_KEY), { ok: false, reason: "not base64url" });
      checked++;
    }
    assert.equal(checked, 2);
  });

  it("rejects keys over 2048 characters and keys too short to hold a signature", async () => {
    assert.deepEqual(await verifyLicenseKey(`WAX1-${"A".repeat(2044)}`, TEST_PUBLIC_KEY), { ok: false, reason: "too long" });
    assert.deepEqual(await verifyLicenseKey(`WAX1-${base64urlEncode(new Uint8Array(64))}`, TEST_PUBLIC_KEY), {
      ok: false,
      reason: "too short",
    });
  });

  it("checks v and prd after the signature", async () => {
    const signer = await createLicenseSigner(TEST_SEED);
    const v2 = await signer.signPayloadJson(licensePayloadJson(payload).replace('"v":1', '"v":2'));
    assert.deepEqual(await verifyLicenseKey(v2, TEST_PUBLIC_KEY), { ok: false, reason: "unsupported format version" });
    const otherProduct = await signer.sign({ ...payload, prd: "other" });
    assert.deepEqual(await verifyLicenseKey(otherProduct, TEST_PUBLIC_KEY), { ok: false, reason: "not a Waxseal license" });
    const notJson = await signer.signPayloadJson("not json");
    assert.deepEqual(await verifyLicenseKey(notJson, TEST_PUBLIC_KEY), { ok: false, reason: "payload is not JSON" });
  });
});

describe("license ids and deep links", () => {
  it("derives a stable, well-formed id per PaymentIntent", async () => {
    const a = await licenseIdForPaymentIntent("pi_3QAbCdEfGhIjKlMn0aBcDeFg");
    assert.equal(a, await licenseIdForPaymentIntent("pi_3QAbCdEfGhIjKlMn0aBcDeFg"));
    assert.notEqual(a, await licenseIdForPaymentIntent("pi_3QAbCdEfGhIjKlMn0aBcDeFh"));
    assert.ok(isLicenseId(a), a);
    assert.ok(isLicenseId(VECTOR.payload.lid as string));
    for (let i = 0; i < 50; i++) assert.ok(isLicenseId(randomLicenseId()));
    assert.equal(isLicenseId("lic_ILOU0000000000000"), false);
  });

  it("builds waxseal://activate?key=… that round-trips through URL parsing", () => {
    const link = activationUrl(VECTOR.license_key);
    assert.ok(link.startsWith("waxseal://activate?key=WAX1-"));
    assert.equal(new URL(link).searchParams.get("key"), VECTOR.license_key);
    assert.equal(activationUrl("a+b/c="), "waxseal://activate?key=a%2Bb%2Fc%3D");
  });
});

describe("base64url", () => {
  it("round-trips every length from 0 to 70 bytes", () => {
    for (let length = 0; length <= 70; length++) {
      const bytes = randomBytes(length);
      const text = base64urlEncode(bytes);
      assert.equal(text, Buffer.from(bytes).toString("base64url"));
      assert.deepEqual(base64urlDecode(text), bytes);
    }
  });

  it("rejects impossible lengths", () => {
    assert.equal(base64urlDecode("A"), null);
    assert.equal(base64urlDecode("AAAAA"), null);
  });
});
