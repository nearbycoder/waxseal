/**
 * Local server: the same handler on node:http (default http://127.0.0.1:4201) with a JSON-file
 * store in service/.data/. Reads service/.env.local when present (see .env.example).
 *
 *   npm run dev     restarts on source changes
 *   npm start
 *
 * Adapter-only variables (the handler never sees them):
 *   PORT (4201)   HOST (127.0.0.1)   DATA_DIR (.data)   TRUST_PROXY (false)
 *   LICENSE_SIGNING_KEY_FILE   file holding LICENSE_SIGNING_KEY; relative paths start at service/
 */
import { existsSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { createServer, type IncomingMessage, type ServerResponse } from "node:http";
import path from "node:path";
import { Readable } from "node:stream";
import { pathToFileURL } from "node:url";
import { parseEnv } from "node:util";
import { loadConfig, pickEnv, type Env } from "./config.ts";
import { FileStore } from "./file-store.ts";
import { handle, type Deps } from "./handler.ts";
import { consoleLogger, describeError, type Logger } from "./log.ts";
import type { Store } from "./store.ts";

export const SERVICE_DIR = path.resolve(import.meta.dirname, "..");
export const DEFAULT_PORT = 4201;
export const DEFAULT_HOST = "127.0.0.1";
export const DEV_ALLOWED_ORIGINS = "http://localhost:4200,http://127.0.0.1:4200";

export interface LoadNodeEnvOptions {
  /** .env file to read, or null for none. Default: service/.env.local */
  envFile?: string | null;
  /** Overrides the file. Default: process.env */
  processEnv?: Readonly<Record<string, string | undefined>>;
  /** Highest precedence (the e2e script uses this). */
  overrides?: Readonly<Record<string, string>>;
  /** Base for relative paths. Default: service/ */
  baseDir?: string;
}

export interface NodeEnv {
  /** What the handler receives. */
  env: Env;
  /** Everything that was read, including adapter-only variables. */
  vars: Record<string, string>;
  notes: string[];
}

export async function loadNodeEnv(options: LoadNodeEnvOptions = {}): Promise<NodeEnv> {
  const baseDir = options.baseDir ?? SERVICE_DIR;
  const vars: Record<string, string> = {};
  const notes: string[] = [];
  const envFile = options.envFile === undefined ? path.join(baseDir, ".env.local") : options.envFile;
  if (envFile && existsSync(envFile)) {
    for (const [key, value] of Object.entries(parseEnv(await readFile(envFile, "utf8")))) {
      if (typeof value === "string") vars[key] = value;
    }
    notes.push(`read ${path.relative(baseDir, envFile) || envFile}`);
  }
  for (const [key, value] of Object.entries(options.processEnv ?? process.env)) {
    if (value !== undefined) vars[key] = value;
  }
  Object.assign(vars, options.overrides ?? {});

  if (!vars.LICENSE_SIGNING_KEY && vars.LICENSE_SIGNING_KEY_FILE) {
    const file = path.resolve(baseDir, vars.LICENSE_SIGNING_KEY_FILE);
    try {
      vars.LICENSE_SIGNING_KEY = (await readFile(file, "utf8")).trim();
    } catch (error) {
      const code = (error as NodeJS.ErrnoException).code ?? describeError(error);
      throw new Error(`LICENSE_SIGNING_KEY_FILE: cannot read ${file} (${code})`);
    }
    notes.push(`signing key read from ${file}`);
  }

  // Local convenience: let the marketing site's dev server (port 4200) call the API.
  const live = /^(sk|rk)_live_/.test(vars.STRIPE_SECRET_KEY ?? "");
  if (!vars.ALLOWED_ORIGINS && !live) {
    vars.ALLOWED_ORIGINS = DEV_ALLOWED_ORIGINS;
    notes.push(`ALLOWED_ORIGINS defaulted to ${DEV_ALLOWED_ORIGINS}`);
  }
  return { env: pickEnv(vars), vars, notes };
}

export interface StartServerOptions {
  env: Env;
  port?: number;
  host?: string;
  /** Where store.json lives when no store is given. Default: service/.data */
  dataDir?: string;
  store?: Store;
  /** Take the client IP from the last X-Forwarded-For hop. Only behind your own reverse proxy. */
  trustProxy?: boolean;
  /** Extra handler dependencies (fetch, stripe, email, now). */
  deps?: Omit<Deps, "store" | "clientIp" | "waitUntil" | "log">;
  log?: Logger;
  /** One line per request (never the query string, which can carry a client secret). Default true. */
  accessLog?: boolean;
}

export interface RunningServer {
  url: string;
  store: Store;
  close(): Promise<void>;
}

export async function startServer(options: StartServerOptions): Promise<RunningServer> {
  const port = options.port ?? DEFAULT_PORT;
  const host = options.host ?? DEFAULT_HOST;
  const log = options.log ?? consoleLogger;
  const store = options.store ?? new FileStore(path.join(options.dataDir ?? path.join(SERVICE_DIR, ".data"), "store.json"));
  const origin = `http://${host.includes(":") ? `[${host}]` : host}:${port}`;
  const background = new Set<Promise<unknown>>();

  async function serve(req: IncomingMessage, res: ServerResponse): Promise<void> {
    const started = performance.now();
    let status = 500;
    try {
      const response = await handle(toWebRequest(req, origin), options.env, {
        ...options.deps,
        log,
        store,
        clientIp: clientIpOf(req, options.trustProxy === true),
        waitUntil: (promise) => {
          const tracked: Promise<unknown> = promise.catch(() => {}).finally(() => background.delete(tracked));
          background.add(tracked);
        },
      });
      status = response.status;
      await sendWebResponse(res, response);
    } catch (error) {
      log.error("node adapter error", { error: describeError(error) });
      if (!res.headersSent) {
        res.statusCode = 500;
        res.setHeader("Content-Type", "application/json; charset=utf-8");
      }
      res.end(JSON.stringify({ error: "internal_error", message: "Something went wrong. Please try again." }));
    } finally {
      if (options.accessLog !== false) {
        const pathOnly = (req.url ?? "/").split("?")[0];
        console.log(`${req.method} ${pathOnly} ${status} ${Math.round(performance.now() - started)}ms`);
      }
    }
  }

  const server = createServer((req, res) => {
    void serve(req, res);
  });
  await new Promise<void>((resolve, reject) => {
    const onError = (error: Error) => reject(error);
    server.once("error", onError);
    server.listen(port, host, () => {
      server.off("error", onError);
      resolve();
    });
  });

  return {
    url: origin,
    store,
    async close() {
      await new Promise<void>((resolve) => {
        server.close(() => resolve());
        server.closeAllConnections();
      });
      await Promise.allSettled([...background]);
    },
  };
}

const HOP_BY_HOP = new Set(["connection", "keep-alive", "proxy-connection", "transfer-encoding", "upgrade", "te", "trailer"]);

function toWebRequest(req: IncomingMessage, origin: string): Request {
  const headers = new Headers();
  for (let i = 0; i + 1 < req.rawHeaders.length; i += 2) {
    const name = req.rawHeaders[i]!;
    if (!HOP_BY_HOP.has(name.toLowerCase())) headers.append(name, req.rawHeaders[i + 1]!);
  }
  const method = req.method ?? "GET";
  const init: RequestInit & { duplex?: "half" } = { method, headers };
  if (method !== "GET" && method !== "HEAD") {
    init.body = Readable.toWeb(req) as unknown as ReadableStream<Uint8Array>;
    init.duplex = "half";
  }
  return new Request(new URL(req.url ?? "/", origin), init);
}

async function sendWebResponse(res: ServerResponse, response: Response): Promise<void> {
  res.statusCode = response.status;
  response.headers.forEach((value, name) => res.setHeader(name, value));
  res.end(response.body ? Buffer.from(await response.arrayBuffer()) : undefined);
}

function clientIpOf(req: IncomingMessage, trustProxy: boolean): string | null {
  if (trustProxy) {
    const header = req.headers["x-forwarded-for"];
    const hops = (Array.isArray(header) ? header.join(",") : (header ?? "")).split(",").map((hop) => hop.trim());
    const last = hops.filter(Boolean).at(-1);
    if (last) return last;
  }
  const address = req.socket.remoteAddress;
  return address ? address.replace(/^::ffff:/, "") : null;
}

async function main(): Promise<void> {
  let nodeEnv: NodeEnv;
  try {
    nodeEnv = await loadNodeEnv();
  } catch (error) {
    console.error(`[waxseal] ${describeError(error)}`);
    process.exit(1);
  }
  const { env, vars, notes } = nodeEnv;
  const port = vars.PORT ? Number(vars.PORT) : DEFAULT_PORT;
  const host = vars.HOST || DEFAULT_HOST;
  const dataDir = path.resolve(SERVICE_DIR, vars.DATA_DIR || ".data");

  let server: RunningServer;
  try {
    server = await startServer({ env, port, host, dataDir, trustProxy: /^(1|true|yes)$/i.test(vars.TRUST_PROXY ?? "") });
  } catch (error) {
    const code = (error as NodeJS.ErrnoException).code;
    console.error(code === "EADDRINUSE" ? `[waxseal] port ${port} is already in use` : `[waxseal] could not start: ${describeError(error)}`);
    process.exit(1);
  }

  const config = loadConfig(env);
  const missing = (["STRIPE_SECRET_KEY", "STRIPE_PUBLISHABLE_KEY", "STRIPE_WEBHOOK_SECRET", "LICENSE_SIGNING_KEY"] as const).filter(
    (key) => !env[key],
  );
  const problems = [...config.problems].map(([key, problem]) => `${key} ${problem}`);
  console.log(
    [
      `Waxseal license service (local) on ${server.url}`,
      `  Stripe:   ${config.testMode ? "test" : "LIVE"} mode via ${config.stripeApiBase}`,
      `  Email:    ${config.emailProvider}${config.emailProvider === "log" ? " (printed here, not delivered)" : ""}`,
      `  Storage:  ${path.join(dataDir, "store.json")}`,
      `  CORS:     ${[...config.allowedOrigins].join(", ") || "(no browser origins allowed)"}`,
      ...(notes.length ? [`  Notes:    ${notes.join("; ")}`] : []),
      ...(missing.length ? [`  Missing:  ${missing.join(", ")} (endpoints that need them answer 503)`] : []),
      ...(problems.length ? [`  Problems: ${problems.join("; ")}`] : []),
    ].join("\n"),
  );

  const shutdown = () => {
    void server.close().then(() => process.exit(0));
  };
  process.once("SIGINT", shutdown);
  process.once("SIGTERM", shutdown);
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  await main();
}
