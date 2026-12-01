/**
 * Email behind a provider interface, chosen by EMAIL_PROVIDER:
 *   log      (default) prints the message to the log; nothing is delivered. For development.
 *   resend   https://resend.com, EMAIL_API_KEY is an API key (re_…).
 *   postmark https://postmarkapp.com, EMAIL_API_KEY is a Server API token.
 * Both real providers are called with fetch, so this runs on any host.
 */
import { requireConfigured, type Config } from "./config.ts";
import { isRecord, type Logger } from "./log.ts";
import type { FetchFn } from "./stripe.ts";

export interface EmailMessage {
  to: string;
  subject: string;
  text: string;
  html: string;
  /** Lets providers that support it drop a duplicate send (Resend's Idempotency-Key). */
  idempotencyKey?: string;
  /** Short category label: "license" or "recovery". */
  tag?: string;
}

export interface EmailSender {
  readonly provider: string;
  send(message: EmailMessage): Promise<{ id?: string }>;
}

export class EmailError extends Error {
  readonly status: number | undefined;

  constructor(message: string, status?: number) {
    super(message);
    this.name = "EmailError";
    this.status = status;
  }
}

export const RESEND_ENDPOINT = "https://api.resend.com/emails";
export const POSTMARK_ENDPOINT = "https://api.postmarkapp.com/email";
const TIMEOUT_MS = 10_000;

export interface EmailDeps {
  fetch: FetchFn;
  log: Logger;
}

/** Builds the sender for the configured provider. Throws ConfigError when it is misconfigured. */
export function createEmailSender(config: Config, deps: EmailDeps): EmailSender {
  requireConfigured(config, "EMAIL_PROVIDER", config.emailProvider);
  switch (config.emailProvider) {
    case "log":
      return logEmailSender(deps.log, config.testMode);
    case "resend":
      return resendEmailSender(
        requireConfigured(config, "EMAIL_FROM", config.emailFrom),
        requireConfigured(config, "EMAIL_API_KEY", config.emailApiKey),
        deps.fetch,
      );
    case "postmark":
      return postmarkEmailSender(
        requireConfigured(config, "EMAIL_FROM", config.emailFrom),
        requireConfigured(config, "EMAIL_API_KEY", config.emailApiKey),
        deps.fetch,
      );
  }
}

export function logEmailSender(log: Logger, testMode: boolean): EmailSender {
  return {
    provider: "log",
    async send(message) {
      if (!testMode) {
        log.warn("EMAIL_PROVIDER is log in live mode: this email was not delivered", { tag: message.tag ?? null });
      }
      const body = message.text
        .trimEnd()
        .split("\n")
        .map((line) => `  | ${line}`)
        .join("\n");
      log.info(`email not delivered (EMAIL_PROVIDER=log)\n  To: ${message.to}\n  Subject: ${message.subject}\n${body}`);
      return {};
    },
  };
}

export function resendEmailSender(from: string, apiKey: string, fetchFn: FetchFn): EmailSender {
  return {
    provider: "resend",
    async send(message) {
      const headers: Record<string, string> = {
        Authorization: `Bearer ${apiKey}`,
        "Content-Type": "application/json",
      };
      if (message.idempotencyKey) headers["Idempotency-Key"] = message.idempotencyKey;
      const response = await fetchFn(RESEND_ENDPOINT, {
        method: "POST",
        headers,
        body: JSON.stringify({
          from,
          to: [message.to],
          subject: message.subject,
          text: message.text,
          html: message.html,
          ...(message.tag ? { tags: [{ name: "category", value: message.tag }] } : {}),
        }),
        signal: AbortSignal.timeout(TIMEOUT_MS),
      });
      const body = await readJson(response);
      if (!response.ok) {
        const detail = isRecord(body) && typeof body.message === "string" ? body.message : "";
        throw new EmailError(`Resend responded ${response.status}${detail ? `: ${detail}` : ""}`, response.status);
      }
      return isRecord(body) && typeof body.id === "string" ? { id: body.id } : {};
    },
  };
}

export function postmarkEmailSender(from: string, serverToken: string, fetchFn: FetchFn): EmailSender {
  return {
    provider: "postmark",
    async send(message) {
      const response = await fetchFn(POSTMARK_ENDPOINT, {
        method: "POST",
        headers: {
          "X-Postmark-Server-Token": serverToken,
          Accept: "application/json",
          "Content-Type": "application/json",
        },
        body: JSON.stringify({
          From: from,
          To: message.to,
          Subject: message.subject,
          TextBody: message.text,
          HtmlBody: message.html,
          MessageStream: "outbound",
          ...(message.tag ? { Tag: message.tag } : {}),
        }),
        signal: AbortSignal.timeout(TIMEOUT_MS),
      });
      const body = await readJson(response);
      const errorCode = isRecord(body) && typeof body.ErrorCode === "number" ? body.ErrorCode : 0;
      if (!response.ok || errorCode !== 0) {
        const detail = isRecord(body) && typeof body.Message === "string" ? body.Message : "";
        throw new EmailError(
          `Postmark responded ${response.status} (ErrorCode ${errorCode})${detail ? `: ${detail}` : ""}`,
          response.status,
        );
      }
      return isRecord(body) && typeof body.MessageID === "string" ? { id: body.MessageID } : {};
    },
  };
}

async function readJson(response: Response): Promise<unknown> {
  try {
    return JSON.parse(await response.text());
  } catch {
    return null;
  }
}
