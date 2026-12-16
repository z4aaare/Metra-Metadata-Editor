// Tiny static server to preview the UI in a browser (uses the mock backend in src/preview.js).
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
const root = resolve(fileURLToPath(new URL("../src/", import.meta.url)));
const types = { ".svg": "image/svg+xml", ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
createServer(async (req, res) => {
  let requestPath;
  try {
    requestPath = decodeURIComponent(req.url.split("?")[0]);
  } catch {
    res.writeHead(403).end("Forbidden");
    return;
  }
  const filePath = resolve(root, requestPath === "/" ? "index.html" : `.${requestPath}`);
  if (filePath !== root && !filePath.startsWith(`${root}${sep}`)) {
    res.writeHead(403).end("Forbidden");
    return;
  }
  try {
    res.writeHead(200, { "Content-Type": types[extname(filePath)] || "application/octet-stream" });
    res.end(await readFile(filePath));
  } catch { res.writeHead(404).end("Not found"); }
}).listen(5173, "127.0.0.1", () => console.log("Preview: http://127.0.0.1:5173"));
