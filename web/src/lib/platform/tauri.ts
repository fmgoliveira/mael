/**
 * The few Tauri calls the UI needs, made straight on the internals the shell injects. That keeps
 * `@tauri-apps/api` out of the web bundle: the browser build never loads any of this.
 */

interface Internals {
  invoke(
    cmd: string,
    args?: Record<string, unknown> | ArrayBuffer | Uint8Array,
    options?: { headers?: Record<string, string> },
  ): Promise<unknown>;
  transformCallback(cb: (e: unknown) => void, once?: boolean): number;
}

function internals(): Internals {
  const i = (window as unknown as { __TAURI_INTERNALS__?: Internals }).__TAURI_INTERNALS__;
  if (!i) throw new Error('not running inside the Windows app');
  return i;
}

/** Calls a Rust command. */
export function invoke<T = void>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return internals().invoke(cmd, args) as Promise<T>;
}

/** Listens to an event emitted by the Rust side or another window; returns the unsubscriber. */
export async function listen<T>(event: string, handler: (payload: T) => void): Promise<() => void> {
  const i = internals();
  const id = (await i.invoke('plugin:event|listen', {
    event,
    target: { kind: 'Any' },
    handler: i.transformCallback((e) => handler((e as { payload: T }).payload)),
  })) as number;
  return () => void i.invoke('plugin:event|unlisten', { event, eventId: id });
}

/** Calls a Rust command with a raw binary body (no JSON round trip for files) and string headers. */
export function invokeRaw<T = void>(
  cmd: string,
  body: ArrayBuffer,
  headers: Record<string, string>,
): Promise<T> {
  return internals().invoke(cmd, body, { headers }) as Promise<T>;
}
