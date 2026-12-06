// A playground link: what to open, in the page's address after `#`.
//
//   c  the chit
//   s  the printer settings, as a settings file holds them
//   v  values for the chit's {params}, as a JSON object
//   d  a folder, from the playground's files.json: the files the chit and the
//      settings may read ({image}, {include}, fonts, logos)
//
// c, s and v are UTF-8, compressed with deflate-raw (CompressionStream), then
// written in base64url. The playground's Share button and the book's
// playground buttons (docs/chit-play.js) both use this module.

const MAX = 1 << 20;

async function pack(text) {
  const deflated = new Blob([text]).stream().pipeThrough(new CompressionStream("deflate-raw"));
  const b = new Uint8Array(await new Response(deflated).arrayBuffer());
  let bin = "";
  for (let i = 0; i < b.length; i += 0x8000) bin += String.fromCharCode(...b.subarray(i, i + 0x8000));
  return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

// The text back, or an error: it isn't base64url, deflate-raw or UTF-8, or
// it's over a megabyte.
async function unpack(code) {
  if (!/^[\w-]+$/.test(code)) throw new Error("not base64url");
  const b = Uint8Array.from(atob(code.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
  const reader = new Blob([b]).stream().pipeThrough(new DecompressionStream("deflate-raw")).getReader();
  const parts = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.length;
    if (size > MAX) {
      reader.cancel();
      throw new Error("too long");
    }
    parts.push(value);
  }
  return new TextDecoder("utf-8", { fatal: true }).decode(await new Blob(parts).arrayBuffer());
}

/** The link to `play` (the playground's URL) that opens `chit`, with the
 * settings, values and folder if given. */
export async function link(play, { chit, settings, values, folder }) {
  let hash = "c=" + (await pack(chit));
  if (settings) hash += "&s=" + (await pack(settings));
  if (values && Object.keys(values).length) hash += "&v=" + (await pack(JSON.stringify(values)));
  if (folder) hash += "&d=" + encodeURIComponent(folder);
  return play + "#" + hash;
}

/** What a link's hash (`#c=…&s=…`) opens: null if it has no chit; throws if
 * a part can't be read. Values are kept only as text. */
export async function read(hash) {
  const q = new URLSearchParams(hash.replace(/^#/, ""));
  if (!q.has("c")) return null;
  const out = { chit: await unpack(q.get("c")), settings: "", values: Object.create(null), folder: q.get("d") };
  if (q.has("s")) out.settings = await unpack(q.get("s"));
  if (q.has("v")) {
    const v = JSON.parse(await unpack(q.get("v")));
    if (!v || typeof v !== "object" || Array.isArray(v)) throw new Error("values aren't an object");
    for (const [k, x] of Object.entries(v)) if (typeof x === "string" || typeof x === "number") out.values[k] = String(x);
  }
  return out;
}
