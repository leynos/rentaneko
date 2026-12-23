/** @file Run one private loopback server from a versioned Rentaneko config. */
import { simulation, type CommentsOptions, type InitialState } from "simulacat-core";

const host = "127.0.0.1";
const maxConfigBytes = 8 * 1024 * 1024;
type Listener = Awaited<ReturnType<ReturnType<typeof simulation>["listen"]>>;

/** Reject arrays and null at each required object boundary. */
function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** Emit only protocol fields. Never include credentials or raw errors. */
function emit(fields: Record<string, unknown>): void {
  process.stdout.write(JSON.stringify({ version: 1, ...fields }) + "\n");
}

/** Port zero keeps allocation atomic with binding to the private interface. */
function isPrivateBind(bind: unknown): boolean {
  return isObject(bind) && bind.host === host && bind.port === 0;
}

/** Reject large configurations before reading the private file into memory. */
async function readConfig(): Promise<unknown> {
  const filename = process.argv[2];
  if (!filename) throw new Error("Missing configuration");
  const file = Bun.file(filename);
  if (file.size > maxConfigBytes) throw new Error("Configuration too large");
  return file.json();
}

/** Defaults apply only when the optional field is absent. */
function commentOptions(value: unknown): CommentsOptions {
  if (value === undefined) return {};
  if (!isObject(value)) throw new Error("Invalid comment configuration");
  return value as CommentsOptions;
}

/** Validate the transport envelope. Core validates both domain objects. */
function parseConfig(config: unknown) {
  if (!isObject(config) || config.version !== 1) throw new Error("Invalid version");
  if (!isPrivateBind(config.bind)) throw new Error("Invalid binding");
  if (!isObject(config.initialState)) throw new Error("Missing initial state");

  return {
    initialState: config.initialState as InitialState,
    comments: commentOptions(config.comments),
  };
}

/** Publish redacted completions after Core has chosen the response status. */
async function openServer(): Promise<Listener> {
  const app = simulation({
    ...parseConfig(await readConfig()),
    onRequest({ sequence, method, route, status }) {
      emit({ event: "request", sequence, method, route, status });
    },
  });
  return app.listen(0, host);
}

let closing = false;
let listener: Listener | undefined;

/** Queue termination behind all protocol writes, including the final event. */
function finish(code: number): void {
  process.stdout.end(() => process.exit(code));
}

/** Parent death, normal shutdown and signals all close the same listener. */
async function close(): Promise<void> {
  if (closing) return;
  closing = true;
  try {
    await listener?.ensureClose();
    finish(0);
  } catch {
    finish(1);
  }
}

process.on("SIGTERM", close);
process.on("SIGINT", close);
process.stdin.on("end", close);
process.stdin.resume();

try {
  listener = await openServer();
  const address = listener.server.address();
  if (
    !address || typeof address === "string" || address.address !== host ||
    !Number.isInteger(address.port) || address.port < 1 || address.port > 65535
  ) {
    throw new Error("Unexpected listening address");
  }
  emit({ event: "listening", host, port: address.port });
} catch {
  emit({ event: "error", message: "Invalid configuration or unavailable listener" });
  finish(1);
}
