/**
 * A JSON-file Store for the local Node server (default service/.data/store.json). One process
 * only; writes are serialized and atomic (temp file + rename) and the file is private (0600)
 * because it holds license keys and buyer emails.
 */
import { mkdir, readFile, rename, writeFile } from "node:fs/promises";
import path from "node:path";
import type { PutOptions, Store } from "./store.ts";

interface Entry {
  value: string;
  expiresAt?: number;
}

export class FileStore implements Store {
  readonly file: string;
  private readonly now: () => number;
  private readonly entries = new Map<string, Entry>();
  private readonly ready: Promise<void>;
  private writes: Promise<void> = Promise.resolve();

  constructor(file: string, now: () => number = Date.now) {
    this.file = file;
    this.now = now;
    this.ready = this.load();
  }

  private async load(): Promise<void> {
    let text: string;
    try {
      text = await readFile(this.file, "utf8");
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === "ENOENT") return;
      throw error;
    }
    const data = JSON.parse(text) as Record<string, Entry>;
    for (const [key, entry] of Object.entries(data)) {
      if (entry && typeof entry.value === "string") this.entries.set(key, entry);
    }
  }

  async get(key: string): Promise<string | null> {
    await this.ready;
    const entry = this.entries.get(key);
    if (!entry) return null;
    if (entry.expiresAt !== undefined && entry.expiresAt <= this.now()) {
      this.entries.delete(key);
      return null;
    }
    return entry.value;
  }

  async put(key: string, value: string, options?: PutOptions): Promise<void> {
    await this.ready;
    const entry: Entry = { value };
    if (options?.ttlSeconds) entry.expiresAt = this.now() + options.ttlSeconds * 1000;
    this.entries.set(key, entry);
    await this.flush();
  }

  private flush(): Promise<void> {
    const write = async (): Promise<void> => {
      const now = this.now();
      const data: Record<string, Entry> = {};
      for (const [key, entry] of this.entries) {
        if (entry.expiresAt === undefined || entry.expiresAt > now) data[key] = entry;
      }
      await mkdir(path.dirname(this.file), { recursive: true, mode: 0o700 });
      const temp = `${this.file}.${process.pid}.tmp`;
      await writeFile(temp, `${JSON.stringify(data, null, 1)}\n`, { mode: 0o600 });
      await rename(temp, this.file);
    };
    this.writes = this.writes.then(write, write);
    return this.writes;
  }
}
