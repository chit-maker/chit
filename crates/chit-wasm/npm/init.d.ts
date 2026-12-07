// Loading the WebAssembly, declared without the DOM library, so that a Node
// project's type check passes on it: build.sh puts this in place of
// wasm-bindgen's own declarations, which name DOM types (Response,
// BufferSource, WebAssembly.Module).

/**
 * Where `init` loads the WebAssembly from: its URL (a string or a `URL`), a
 * `fetch` `Response`, the `.wasm` file's bytes, or a compiled
 * `WebAssembly.Module`.
 */
export type InitInput = string | { readonly href: string } | ArrayBuffer | ArrayBufferView | object;

/** What `initSync` loads: the `.wasm` file's bytes, or a compiled `WebAssembly.Module`. */
export type SyncInitInput = ArrayBuffer | ArrayBufferView | object;

/** Loads the WebAssembly from bytes or a module, at once. Loading it again does nothing. */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): unknown;

/** Loads the WebAssembly; by default it fetches `chit_bg.wasm` from beside the module. */
export default function __wbg_init(
    module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>,
): Promise<unknown>;
