// @chit-maker/chit in a browser or a bundler: `await init()` once loads the
// WebAssembly (chit_bg.wasm, beside this file), then `new Chit(…)`.
export { default, default as init, initSync, Chit } from "./chit.js";
