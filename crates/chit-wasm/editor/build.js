// Bundles editor.js into ../demo/editor.bundle.js, one script with no imports,
// exposing `ChitEditor`. Run `npm ci && npm run build` after changing it.
import { build } from "esbuild";
await build({
  entryPoints: ["editor.js"],
  bundle: true,
  minify: true,
  format: "iife",
  globalName: "ChitEditor",
  outfile: "../demo/editor.bundle.js",
  legalComments: "none",
});
console.log("wrote ../demo/editor.bundle.js");
