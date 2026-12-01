/**
 * Starts stripe-mock on this machine's ports (HTTP 4210, HTTPS 4211; never the default 12111),
 * or reuses one already listening there. Only a process started here is stopped by stop().
 *
 * Install: brew install stripe/stripe-mock/stripe-mock   (or set STRIPE_MOCK_BIN)
 */
import { spawn, type ChildProcess } from "node:child_process";

export const STRIPE_MOCK_HTTP_PORT = 4210;
export const STRIPE_MOCK_HTTPS_PORT = 4211;
export const STRIPE_MOCK_URL = `http://localhost:${STRIPE_MOCK_HTTP_PORT}`;

export interface StripeMockHandle {
  url: string;
  version: string;
  startedHere: boolean;
  stop(): Promise<void>;
}

/** stripe-mock is not installed (spawn failed with ENOENT). */
export class StripeMockUnavailable extends Error {
  constructor(message: string) {
    super(message);
    this.name = "StripeMockUnavailable";
  }
}

async function probe(url: string): Promise<string | "other" | null> {
  try {
    const response = await fetch(`${url}/v1/payment_intents/pi_probe`, {
      headers: { Authorization: "Bearer sk_test_probe" },
      signal: AbortSignal.timeout(1500),
    });
    await response.body?.cancel();
    return response.headers.get("stripe-mock-version") ?? "other";
  } catch {
    return null;
  }
}

export async function ensureStripeMock(): Promise<StripeMockHandle> {
  const running = await probe(STRIPE_MOCK_URL);
  if (running === "other") {
    throw new Error(`port ${STRIPE_MOCK_HTTP_PORT} is in use by something that is not stripe-mock`);
  }
  if (running) return { url: STRIPE_MOCK_URL, version: running, startedHere: false, stop: async () => {} };

  const binary = process.env.STRIPE_MOCK_BIN ?? "stripe-mock";
  const child: ChildProcess = spawn(
    binary,
    ["-http-port", String(STRIPE_MOCK_HTTP_PORT), "-https-port", String(STRIPE_MOCK_HTTPS_PORT)],
    { stdio: ["ignore", "pipe", "pipe"] },
  );
  let output = "";
  const keepTail = (chunk: Buffer) => {
    output = (output + chunk.toString("utf8")).slice(-2000);
  };
  child.stdout?.on("data", keepTail);
  child.stderr?.on("data", keepTail);
  const killOnExit = () => child.kill("SIGTERM");
  process.once("exit", killOnExit);

  const failed = new Promise<never>((_, reject) => {
    child.once("error", (error: NodeJS.ErrnoException) => {
      reject(
        error.code === "ENOENT"
          ? new StripeMockUnavailable(`stripe-mock not found (${binary}); brew install stripe/stripe-mock/stripe-mock`)
          : error,
      );
    });
    child.once("exit", (code) => reject(new Error(`stripe-mock exited early (code ${code}): ${output.trim()}`)));
  });
  failed.catch(() => {});

  const deadline = Date.now() + 15_000;
  let version: string | null = null;
  while (!version) {
    if (Date.now() > deadline) {
      child.kill("SIGTERM");
      throw new Error(`stripe-mock did not start within 15 s: ${output.trim()}`);
    }
    await Promise.race([failed, new Promise((resolve) => setTimeout(resolve, 150))]);
    const answer = await probe(STRIPE_MOCK_URL);
    if (answer && answer !== "other") version = answer;
  }

  return {
    url: STRIPE_MOCK_URL,
    version,
    startedHere: true,
    stop: () =>
      new Promise<void>((resolve) => {
        process.off("exit", killOnExit);
        if (child.exitCode !== null || child.signalCode !== null) return resolve();
        child.once("exit", () => resolve());
        child.kill("SIGTERM");
      }),
  };
}
