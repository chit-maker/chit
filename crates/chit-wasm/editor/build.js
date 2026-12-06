// Bundles editor.js into ../demo/editor.bundle.js, one script with no imports,
// exposing `ChitEditor`, and writes the licences of the packages bundled in
// it to ../demo/editor.bundle.licences.txt. Run `npm ci && npm run build`
// after changing it.
import { build } from "esbuild";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const { metafile } = await build({
  entryPoints: ["editor.js"],
  bundle: true,
  minify: true,
  format: "iife",
  globalName: "ChitEditor",
  outfile: "../demo/editor.bundle.js",
  legalComments: "none",
  metafile: true,
});
console.log("wrote ../demo/editor.bundle.js");

// Each package a bundled file comes from, with its licence text.
const packages = new Set();
for (const input of Object.keys(metafile.inputs)) {
  const m = input.match(/node_modules\/((?:@[^/]+\/)?[^/]+)\//);
  if (m) packages.add(m[1]);
}
let text = "Packages bundled in editor.bundle.js, and their licences.\n";
for (const name of [...packages].sort()) {
  const dir = join("node_modules", name);
  const pkg = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
  const file = ["LICENSE", "LICENSE.md", "LICENSE.txt", "license"].map((f) => join(dir, f)).find((f) => existsSync(f));
  text += `\n${"=".repeat(72)}\n${name} ${pkg.version} (${pkg.license})\n\n`;
  text += file ? readFileSync(file, "utf8").trim() + "\n" : `No licence file; the package says ${pkg.license}.\n`;
}
writeFileSync("../demo/editor.bundle.licences.txt", text);
console.log(`wrote ../demo/editor.bundle.licences.txt (${packages.size} packages)`);
