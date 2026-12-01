/** Small HTTP helpers on Web-standard Request/Response. */
import { utf8DecodeStrict } from "./encoding.ts";
import { isRecord } from "./log.ts";

export class HttpError extends Error {
  readonly status: number;
  readonly code: string;
  readonly headers: Record<string, string>;

  constructor(status: number, code: string, message: string, headers: Record<string, string> = {}) {
    super(message);
    this.name = "HttpError";
    this.status = status;
    this.code = code;
    this.headers = headers;
  }
}

const BASE_HEADERS = {
  "Content-Type": "application/json; charset=utf-8",
  "Cache-Control": "no-store",
  "X-Content-Type-Options": "nosniff",
};

export function jsonResponse(status: number, body: unknown, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), { status, headers: { ...BASE_HEADERS, ...headers } });
}

export function errorResponse(status: number, code: string, message: string, headers: Record<string, string> = {}): Response {
  return jsonResponse(status, { error: code, message }, headers);
}

/** Copies a response with extra headers (responses from fetch can have immutable headers). */
export function withHeaders(response: Response, headers: Record<string, string>): Response {
  const copy = new Response(response.body, response);
  for (const [name, value] of Object.entries(headers)) copy.headers.set(name, value);
  return copy;
}

/** Reads at most `maxBytes` of the body; larger bodies fail with 413 without being buffered. */
export async function readBodyBytes(request: Request, maxBytes: number): Promise<Uint8Array<ArrayBuffer>> {
  const tooLarge = () => new HttpError(413, "payload_too_large", `Request body must be ${maxBytes} bytes or smaller.`);
  const declared = request.headers.get("Content-Length");
  if (declared !== null && /^\d+$/.test(declared) && Number(declared) > maxBytes) throw tooLarge();
  if (!request.body) return new Uint8Array(0);
  const reader = request.body.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    total += value.byteLength;
    if (total > maxBytes) {
      await reader.cancel().catch(() => {});
      throw tooLarge();
    }
    chunks.push(value);
  }
  const out = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    out.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return out;
}

/** Requires `Content-Type: application/json` and a JSON object body no larger than `maxBytes`. */
export async function readJsonObject(request: Request, maxBytes: number): Promise<Record<string, unknown>> {
  const contentType = request.headers.get("Content-Type") ?? "";
  if (!/^application\/json\s*(;|$)/i.test(contentType.trim())) {
    throw new HttpError(415, "unsupported_media_type", "Send a JSON body with Content-Type: application/json.");
  }
  const bytes = await readBodyBytes(request, maxBytes);
  const text = utf8DecodeStrict(bytes);
  let value: unknown;
  try {
    value = text === null ? undefined : JSON.parse(text);
  } catch {
    value = undefined;
  }
  if (!isRecord(value)) throw new HttpError(400, "invalid_json", "The request body must be a JSON object.");
  return value;
}

export interface CorsDecision {
  allowed: boolean;
  headers: Record<string, string>;
}

/**
 * CORS for browser callers: only origins listed in ALLOWED_ORIGINS get Access-Control-Allow-Origin.
 * Requests without an Origin header (curl, servers) are not cross-origin and pass through.
 */
export function corsFor(origin: string | null, allowedOrigins: ReadonlySet<string>): CorsDecision {
  if (origin === null) return { allowed: true, headers: { Vary: "Origin" } };
  if (!allowedOrigins.has(origin)) return { allowed: false, headers: { Vary: "Origin" } };
  return { allowed: true, headers: { Vary: "Origin", "Access-Control-Allow-Origin": origin } };
}

export function preflightHeaders(methods: readonly string[]): Record<string, string> {
  return {
    "Access-Control-Allow-Methods": [...methods, "OPTIONS"].join(", "),
    "Access-Control-Allow-Headers": "Content-Type",
    "Access-Control-Max-Age": "600",
  };
}
