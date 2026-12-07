// The npm packages as an app gets them: run by test.sh in an empty project with
// only the packed @chit-maker/chit and chit-maker installed. Imports it as Node does, compiles a
// chit, writes its bytes and preview, and compares them, and its problems,
// with the `chit` command built in the repository CHIT_REPO names. The parity test (tests/parity.mjs
// with CHIT_NPM) covers every chit; this covers the package itself: its
// entry points, its files and that it loads with nothing set up.
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import assert from "node:assert/strict";

import init, { init as named, Chit } from "@chit-maker/chit";
import * as scoped from "@chit-maker/chit";
import * as other from "chit-maker";

const NOW = "2026-11-23T19:05:00+09:30";
const src = "{center}{big}{bold}Hello{/bold}{/big}{/center}\nFlat white{leader}4.50\n{italic}Cake{/italic}\n{nope}\n{cut}\n";

// Loaded on import: `new Chit` works before `init()`, which does nothing here.
const chit = new Chit({ now: NOW });
await init();
await named();
const out = chit.compile(src, { name: "smoke.chit" });
writeFileSync("smoke.chit", src);
writeFileSync("smoke.bin", out.bytes);
writeFileSync("smoke.png", out.png);

assert.ok(process.env.CHIT_REPO, "CHIT_REPO must name the repository, whose target/debug has the chit command");
const cli = join(process.env.CHIT_REPO, "target/debug", process.platform === "win32" ? "chit.exe" : "chit");
const run = (...args) => execFileSync(cli, [...args, "--now", NOW, "smoke.chit"], { stdio: ["ignore", "pipe", "ignore"] });
const quiet = (...args) => { try { return run(...args); } catch (e) { return e.stdout; } };
assert.deepEqual(Buffer.from(out.bytes), quiet("compile", "-o", "-"), "the bytes differ from `chit compile`");
quiet("preview", "-o", "cli.png");
assert.deepEqual(Buffer.from(out.png), readFileSync("cli.png"), "the preview differs from `chit preview`");
const problems = JSON.parse(quiet("check", "--format", "json", "--hints").toString());
assert.deepEqual(out.problems, problems, "the problems differ from `chit check`");
assert.equal(chit.version, execFileSync(cli, ["--version"]).toString().trim().split(" ").pop());
assert.deepEqual(out.plan.map((s) => s.how), ["native", "native", "raster", "native"]);

// chit-maker is the same module under another name: the same exports, the
// same Chit, ready on import, giving the same output.
assert.deepEqual(Object.keys(other).sort(), Object.keys(scoped).sort());
for (const k of Object.keys(scoped)) assert.equal(other[k], scoped[k], `chit-maker's ${k} isn't @chit-maker/chit's`);
const viaOther = new other.Chit({ now: NOW }).compile(src, { name: "smoke.chit" });
assert.deepEqual(viaOther.bytes, out.bytes);
assert.deepEqual(viaOther.png, out.png);

// The same package from require(), where Node can require ES modules (22.12 on).
const require = createRequire(import.meta.url);
const [major, minor] = process.versions.node.split(".").map(Number);
if (major > 22 || (major === 22 && minor >= 12)) {
  assert.equal(new (require("@chit-maker/chit").Chit)().version, chit.version);
  assert.equal(require("chit-maker").Chit, Chit);
}

// package.json, built from Cargo.toml, names the engine's version.
const pkg = JSON.parse(readFileSync(require.resolve("@chit-maker/chit/package.json"), "utf8"));
assert.equal(pkg.version, chit.version, "package.json's version isn't the engine's");
const otherPkg = JSON.parse(readFileSync(require.resolve("chit-maker/package.json"), "utf8"));
assert.equal(otherPkg.version, pkg.version);
assert.equal(otherPkg.dependencies["@chit-maker/chit"], pkg.version, "chit-maker must need exactly this version");

console.log(`@chit-maker/chit ${pkg.version}, and chit-maker the same: ${out.bytes.length} bytes, ${out.png.length}-byte PNG, ` +
  `${out.problems.length} problem(s), the same as the chit command`);
