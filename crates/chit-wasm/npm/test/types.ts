// The packages' types as an app uses them, checked by scripts/npm/test.sh with
// tsc --strict, Node's module resolution, no DOM library and no skipLibCheck.
import { readFileSync } from "node:fs";
import init, { Chit, initSync, type ChitConfig, type Output, type Param, type Problem, type Step } from "@chit-maker/chit";
import { Chit as SameChit } from "chit-maker";

await init();
initSync({ module: readFileSync("node_modules/@chit-maker/chit/chit_bg.wasm") });
const config: ChitConfig = { now: "2026-11-23T19:05:00+09:30", limits: { job: "5000mm" }, files: { "a.png": new Uint8Array() } };
const chit: Chit = new SameChit(config);
const out: Output = chit.compile("Hello\n{cut}", { params: { name: "Jo" }, name: "a.chit" });
const bytes: Uint8Array = out.bytes;
const errors: Problem[] = out.problems.filter((p) => p.level === "error");
const raster: Step[] = out.plan.filter((s) => s.how === "raster");
const params: Param[] = chit.params("{params a b=1}");
const png: Uint8Array = chit.preview(bytes);
const sizes: number[] = [png.length, errors.length, raster.length, params.length, chit.dotsPerMm];
const text: string = chit.escape(chit.clean("Jo\nx", 10, false)) + chit.version;
console.log(sizes, text);
