export { Chit, initSync } from "./chit.js";
export type {
    ChitConfig,
    CompileOptions,
    InitInput,
    Output,
    Param,
    Problem,
    Step,
    SyncInitInput,
} from "./chit.js";
import type { InitInput } from "./chit.js";

/**
 * Loads the WebAssembly: await it once before `new Chit` in a browser. By
 * default it fetches `chit_bg.wasm` from beside the module; give its URL or
 * bytes to load it from elsewhere. In Node it's loaded on import, and this
 * does nothing.
 */
export declare function init(
    module_or_path?: { module_or_path: InitInput | Promise<InitInput> },
): Promise<unknown>;
export default init;
