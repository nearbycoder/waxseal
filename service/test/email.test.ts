import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { loadConfig } from "../src/config.ts";
import { formatDate, licenseEmail, recoveryEmail } from "../src/email-templates.ts";
import {
  POSTMARK_ENDPOINT,
  RESEND_ENDPOINT,
  createEmailSender,
  logEmailSender,
  postmarkEmailSender,
  resendEmailSender,
  type EmailMessage,
} from "../src/email.ts";
import { ConfigError } from "../src/config.ts";
import type { FetchFn } from "../src/stripe.ts";
import { VECTOR, capturingLogger, testEnv } from "./support/helpers.ts";

const KEY = VECTOR.license_key;
const LINK = `waxseal://activate?key=${KEY}`;
const SITE = "https://waxseal.example";

const message: EmailMessage = {
  to: "jane@example.com",
  subject: "Your Waxseal license",
  text: "plain",
  html: "<p>html</p>",
  idempotencyKey: "waxseal-license-pi_123",
  tag: "license",
};

function recordingFetch(status: number, body: unknown) {
  const calls: Array<{ url: string; init: RequestInit }> = [];
  const fetchFn: FetchFn = async (input, init) => {
    calls.push({ url: String(input), init: init ?? {} });
    return new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
  };
  return { calls, fetchFn };
}

// No emoji / pictographs anywhere in what buyers read.
const EMOJI = /[\p{Extended_Pictographic}\u{1F000}-\u{1FAFF}]/u;

describe("email templates", () => {
  const license = licenseEmail({
    licenseKey: KEY,
    activationUrl: LINK,
    licenseId: "lic_7Q2M9X4K1B8D3F6H",
    email: "jane@example.com",
    name: 'Jane <script>alert("x")</script> Doe',
    paymentIntentId: "pi_123",
    siteUrl: `${SITE}/`,
  });

  it("license email carries the key, the deep link and the download link in both parts", () => {
    assert.equal(license.subject, "Your Waxseal license");
    for (const part of [license.text, license.html]) {
      assert.ok(part.includes(KEY));
      assert.ok(part.includes(LINK));
      assert.ok(part.includes(`${SITE}/#download`));
      assert.ok(part.includes(`${SITE}/recover/`));
      assert.ok(part.includes("lic_7Q2M9X4K1B8D3F6H"));
    }
  });

  it("escapes buyer-controlled text in HTML", () => {
    assert.ok(!license.html.includes("<script>"));
    assert.ok(license.html.includes("Jane &lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt; Doe &lt;jane@example.com&gt;"));
  });

  it("recovery email lists every key and reads correctly for one or several", () => {
    const one = recoveryEmail({
      email: "jane@example.com",
      siteUrl: SITE,
      licenses: [{ licenseKey: KEY, activationUrl: LINK, licenseId: "lic_A", issuedAt: 1764460800 }],
    });
    assert.equal(one.subject, "Your Waxseal license key");
    assert.ok(one.text.includes("Here it is."));
    assert.ok(one.text.includes("bought 30 November 2025"));
    const two = recoveryEmail({
      email: "jane@example.com",
      siteUrl: SITE,
      licenses: [
        { licenseKey: KEY, activationUrl: LINK, licenseId: "lic_A", issuedAt: 1764460800 },
        { licenseKey: `${KEY}B`, activationUrl: `${LINK}B`, licenseId: "lic_B", issuedAt: 1796000000 },
      ],
    });
    assert.equal(two.subject, "Your Waxseal license keys");
    assert.ok(two.text.includes("Here they are."));
    for (const part of [two.text, two.html]) {
      assert.ok(part.includes("lic_A") && part.includes("lic_B"));
      assert.ok(part.includes(`${KEY}B`));
      assert.ok(part.includes(`${SITE}/#download`));
    }
  });

  it("keeps the brand voice: no exclamation marks, no emoji", () => {
    const recovery = recoveryEmail({
      email: "jane@example.com",
      siteUrl: SITE,
      licenses: [{ licenseKey: KEY, activationUrl: LINK, licenseId: "lic_A", issuedAt: 1764460800 }],
    });
    for (const text of [license.subject, license.text, recovery.subject, recovery.text]) {
      assert.ok(!text.includes("!"), text.slice(0, 40));
      assert.ok(!EMOJI.test(text));
    }
    assert.ok(!EMOJI.test(license.html));
    assert.ok(!license.html.replace("<!doctype", "").includes("!"));
  });

  it("formats dates in UTC", () => {
    assert.equal(formatDate(0), "1 January 1970");
    assert.equal(formatDate(1764460800), "30 November 2025");
  });
});

describe("email providers", () => {
  it("resend: POST /emails with bearer auth, JSON body and Idempotency-Key", async () => {
    const { calls, fetchFn } = recordingFetch(200, { id: "re_msg_1" });
    const result = await resendEmailSender("Waxseal <licenses@waxseal.example>", "re_test_key", fetchFn).send(message);
    assert.deepEqual(result, { id: "re_msg_1" });
    assert.equal(calls.length, 1);
    assert.equal(calls[0]!.url, RESEND_ENDPOINT);
    const headers = new Headers(calls[0]!.init.headers);
    assert.equal(calls[0]!.init.method, "POST");
    assert.equal(headers.get("Authorization"), "Bearer re_test_key");
    assert.equal(headers.get("Idempotency-Key"), "waxseal-license-pi_123");
    assert.deepEqual(JSON.parse(String(calls[0]!.init.body)), {
      from: "Waxseal <licenses@waxseal.example>",
      to: ["jane@example.com"],
      subject: "Your Waxseal license",
      text: "plain",
      html: "<p>html</p>",
      tags: [{ name: "category", value: "license" }],
    });
  });

  it("resend: non-2xx throws with the provider's message", async () => {
    const { fetchFn } = recordingFetch(422, { name: "validation_error", message: "The from address is not verified" });
    await assert.rejects(resendEmailSender("x@waxseal.example", "re_x", fetchFn).send(message), /422: The from address is not verified/);
  });

  it("postmark: POST /email with the server token header and Postmark field names", async () => {
    const { calls, fetchFn } = recordingFetch(200, { ErrorCode: 0, Message: "OK", MessageID: "pm-1" });
    const result = await postmarkEmailSender("licenses@waxseal.example", "pm-token", fetchFn).send(message);
    assert.deepEqual(result, { id: "pm-1" });
    assert.equal(calls[0]!.url, POSTMARK_ENDPOINT);
    const headers = new Headers(calls[0]!.init.headers);
    assert.equal(headers.get("X-Postmark-Server-Token"), "pm-token");
    assert.equal(headers.get("Accept"), "application/json");
    assert.deepEqual(JSON.parse(String(calls[0]!.init.body)), {
      From: "licenses@waxseal.example",
      To: "jane@example.com",
      Subject: "Your Waxseal license",
      TextBody: "plain",
      HtmlBody: "<p>html</p>",
      MessageStream: "outbound",
      Tag: "license",
    });
  });

  it("postmark: a non-zero ErrorCode is a failure even with HTTP 200", async () => {
    const { fetchFn } = recordingFetch(200, { ErrorCode: 406, Message: "Inactive recipient" });
    await assert.rejects(postmarkEmailSender("a@waxseal.example", "t", fetchFn).send(message), /ErrorCode 406/);
  });

  it("log: prints the message instead of sending, and warns in live mode", async () => {
    const log = capturingLogger();
    await logEmailSender(log, true).send({ ...message, text: "line one\nline two" });
    assert.equal(log.lines.length, 1);
    assert.match(log.lines[0]!.message, /To: jane@example.com[\s\S]*\| line one\n {2}\| line two/);
    await logEmailSender(log, false).send(message);
    assert.ok(log.lines.some((line) => line.level === "warn"));
  });

  it("is chosen by EMAIL_PROVIDER and refuses incomplete configuration", () => {
    const deps = { fetch: recordingFetch(200, {}).fetchFn, log: capturingLogger() };
    assert.equal(createEmailSender(loadConfig(testEnv()), deps).provider, "log");
    assert.equal(createEmailSender(loadConfig(testEnv({ EMAIL_PROVIDER: "" })), deps).provider, "log");
    const resend = testEnv({ EMAIL_PROVIDER: "resend", EMAIL_FROM: "a@waxseal.example", EMAIL_API_KEY: "re_x" });
    assert.equal(createEmailSender(loadConfig(resend), deps).provider, "resend");
    const postmark = testEnv({ EMAIL_PROVIDER: "Postmark", EMAIL_FROM: "a@waxseal.example", EMAIL_API_KEY: "t" });
    assert.equal(createEmailSender(loadConfig(postmark), deps).provider, "postmark");
    assert.throws(() => createEmailSender(loadConfig(testEnv({ EMAIL_PROVIDER: "resend" })), deps), ConfigError);
    assert.throws(() => createEmailSender(loadConfig(testEnv({ EMAIL_PROVIDER: "sendmail" })), deps), ConfigError);
  });
});
