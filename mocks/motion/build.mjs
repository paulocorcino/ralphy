// Build the current ADE as an offline motion study. Run with Node 22.18 or later.
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import { dirname, extname, join } from "node:path";

const root = join(import.meta.dirname, "../..");
const ui = join(root, "crates/ralphy-daemon/assets/ui");
const out = join(root, "target");
const read = (file) => readFileSync(file, "utf8");
const mock = (file) => read(join(import.meta.dirname, file));
const encoded = (data) => Buffer.from(data).toString("base64");
const data = (mime, bytes) => `data:${mime};base64,${encoded(bytes)}`;
const js = (source) => data("text/javascript", source);

function markup(path) {
  return read(join(ui, path)).replace(/<!-- part: ([\w.-]+) -->/g, (_, part) => markup(part));
}

function styles(path) {
  const file = join(ui, path);
  return read(file).replace(/url\("([^"]+)"\)/g, (_, ref) => {
    const asset = join(dirname(file), ref.split("?")[0]);
    const mime = extname(asset) === ".svg" ? "image/svg+xml" : "font/" + extname(asset).slice(1);
    return `url("${data(mime, readFileSync(asset))}")`;
  });
}

// Data modules have no base URL. Assign a name to each local import before
// putting it in the import map, including cycles in the page's module graph.
const imports = {};
function include(path, dir = ui) {
  const name = (dir === ui ? "ade/" : "preview/") + path;
  if (Object.hasOwn(imports, name)) return name;
  imports[name] = "";
  const source = read(join(dir, path));
  const code = path.endsWith(".ts") ? stripTypeScriptTypes(source) : source;
  const linked = code
    .replace(/"([.\/]+assets\/wording\/run.json)"/g, (_, ref) =>
      JSON.stringify(data("application/json", readFileSync(join(dir, ref)))),
    )
    .replace(
      /\b(from|import)\s+"\.\/([\w./-]+\.(?:ts|js))"/g,
      (_, keyword, child) => `${keyword} "${include(child, dir)}"`,
    );
  imports[name] = js(linked + "\n//# sourceURL=" + name);
  return name;
}

// Keep the editor lazy. Let its loader resolve the same modules from local data URLs.
function editorPaths(folder = "vs") {
  const paths = {};
  const base = join(ui, "vendor/monaco", folder);
  for (const file of readdirSync(base, { withFileTypes: true })) {
    const name = folder + "/" + file.name;
    if (file.isDirectory()) Object.assign(paths, editorPaths(name));
    else if (file.name === "editor.main.css")
      paths[name] = data("text/css", read(join(base, file.name)));
    else if (file.name.endsWith(".js") && file.name !== "loader.js") {
      const path = folder.endsWith("/assets") ? name : name.slice(0, -3);
      paths[path] = js(read(join(base, file.name))) + "#.js";
    }
  }
  return paths;
}

const start = [
  include("fixture.ts", import.meta.dirname),
  include("main.ts"),
  include("scenes.ts", import.meta.dirname),
]
  .map((name) => `import "${name}";`)
  .join("\n");
const policy =
  "default-src 'none'; script-src data: 'unsafe-inline' 'unsafe-eval'; " +
  "style-src 'unsafe-inline' data:; worker-src blob:; font-src data:; img-src data:; " +
  "connect-src data:; form-action 'none'";
const frame = markup("index.html")
  .replace("<head>", `<head><meta http-equiv="Content-Security-Policy" content="${policy}">`)
  .replace(
    /<link rel="stylesheet" href="([^"]+)" \/>/g,
    (_, file) => `<style>${styles(file)}</style>`,
  )
  .replace(/<link [^>]+>/g, "")
  .replace("</head>", () => `<style>${mock("motion.css")}</style></head>`)
  .replace(
    /<script src="([^"]+)"><\/script>/g,
    (_, file) => `<script src="${js(read(join(ui, file)))}"></script>`,
  )
  .replace(
    '<script type="module" src="main.js"></script>',
    () =>
      `<script type="importmap">${JSON.stringify({ imports })}</script>
    <script>require.config({paths:${JSON.stringify(editorPaths())}});</script>
    <script type="module">${start}</script>`,
  );

mkdirSync(out, { recursive: true });
writeFileSync(join(out, "ralphy-motion.ade.html"), frame);
const page = mock("../motion.html").replace(
  'data-frame="../target/ralphy-motion.ade.html"',
  () => `srcdoc="${frame.replaceAll("&", "&amp;").replaceAll('"', "&quot;")}"`,
);
writeFileSync(join(out, "ralphy-motion.html"), page);
console.log(
  `Built ${join(out, "ralphy-motion.html")} from ${Object.keys(imports).length} modules.`,
);
