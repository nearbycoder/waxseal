/**
 * Storage behind a deliberately small interface, so any key-value store can back the service:
 * Cloudflare KV (`env.LICENSES`), the in-memory store (tests), the JSON-file store (local Node
 * server, see file-store.ts), or an adapter you write for another host.
 */

export interface PutOptions {
  /** Expire the key after this many seconds. */
  ttlSeconds?: number;
}

export interface Store {
  get(key: string): Promise<string | null>;
  put(key: string, value: string, options?: PutOptions): Promise<void>;
}

/** The subset of a Cloudflare KV namespace binding the service uses. */
export interface KVNamespaceLike {
  get(key: string): Promise<string | null>;
  put(key: string, value: string, options?: { expirationTtl?: number }): Promise<void>;
}

/** Cloudflare KV rejects expirationTtl below 60 seconds. */
export const KV_MIN_TTL_SECONDS = 60;

export function kvStore(namespace: KVNamespaceLike): Store {
  return {
    get: (key) => namespace.get(key),
    put: (key, value, options) =>
      options?.ttlSeconds
        ? namespace.put(key, value, { expirationTtl: Math.max(KV_MIN_TTL_SECONDS, Math.ceil(options.ttlSeconds)) })
        : namespace.put(key, value),
  };
}

interface Entry {
  value: string;
  expiresAt?: number;
}

export class MemoryStore implements Store {
  readonly entries = new Map<string, Entry>();
  private readonly now: () => number;

  constructor(now: () => number = Date.now) {
    this.now = now;
  }

  async get(key: string): Promise<string | null> {
    const entry = this.entries.get(key);
    if (!entry) return null;
    if (entry.expiresAt !== undefined && entry.expiresAt <= this.now()) {
      this.entries.delete(key);
      return null;
    }
    return entry.value;
  }

  async put(key: string, value: string, options?: PutOptions): Promise<void> {
    const entry: Entry = { value };
    if (options?.ttlSeconds) entry.expiresAt = this.now() + options.ttlSeconds * 1000;
    this.entries.set(key, entry);
  }
}

export async function getJson<T>(store: Store, key: string): Promise<T | null> {
  const raw = await store.get(key);
  if (raw === null) return null;
  try {
    return JSON.parse(raw) as T;
  } catch {
    return null;
  }
}

export async function putJson(store: Store, key: string, value: unknown, options?: PutOptions): Promise<void> {
  await store.put(key, JSON.stringify(value), options);
}
