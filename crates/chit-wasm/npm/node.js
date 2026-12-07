// @chit-maker/chit in Node: the WebAssembly is read from beside this file and
// loaded as the module is imported, so `new Chit(…)` works straight away.
// Loading it synchronously keeps the module free of top-level await, so
// `require("@chit-maker/chit")` works too where Node can require ES modules.
import { readFileSync } from "node:fs";
import { initSync } from "./chit.js";

initSync({ module: readFileSync(new URL("./chit_bg.wasm", import.meta.url)) });

export { initSync, Chit } from "./chit.js";

/** Already loaded in Node: here so that code written for the browser runs unchanged. */
export async function init() {}
export default init;
