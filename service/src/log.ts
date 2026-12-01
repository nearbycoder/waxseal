export type LogFields = Record<string, unknown>;

/** Minimal structured logger. Never pass secrets, client secrets or signing material in fields. */
export interface Logger {
  info(message: string, fields?: LogFields): void;
  warn(message: string, fields?: LogFields): void;
  error(message: string, fields?: LogFields): void;
}

function format(level: string, message: string, fields?: LogFields): string {
  const suffix = fields && Object.keys(fields).length > 0 ? ` ${JSON.stringify(fields)}` : "";
  return `[waxseal] ${level}: ${message}${suffix}`;
}

export const consoleLogger: Logger = {
  info: (message, fields) => console.log(format("info", message, fields)),
  warn: (message, fields) => console.warn(format("warn", message, fields)),
  error: (message, fields) => console.error(format("error", message, fields)),
};

export function describeError(error: unknown): string {
  if (error instanceof Error) return `${error.name}: ${error.message}`;
  return String(error);
}

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
