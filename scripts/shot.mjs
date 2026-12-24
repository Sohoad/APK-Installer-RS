// Dev-only: capture a screenshot from our own WebView via CDP.
// Usage: node scripts/shot.mjs docs/screenshots/install-page.png
import fs from "node:fs";
import path from "node:path";

const out = process.argv[2];
if (!out) throw new Error("usage: node scripts/shot.mjs <out.png>");
const port = process.env.CDP_PORT ?? "9222";
const list = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = list.find((t) => t.type === "page") ?? list[0];
if (!page) throw new Error("no page target");
const ws = new WebSocket(page.webSocketDebuggerUrl);
let id = 1;
const pending = new Map();
ws.addEventListener("message", (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) {
    pending.get(msg.id)(msg);
    pending.delete(msg.id);
  }
});
await new Promise((res, rej) => {
  ws.addEventListener("open", res);
  ws.addEventListener("error", rej);
});
const send = (method, params = {}) =>
  new Promise((res) => {
    const myId = id++;
    pending.set(myId, res);
    ws.send(JSON.stringify({ id: myId, method, params }));
  });
// Bring the WebView to the foreground first: an occluded WebView2 window may
// not repaint, which would make captureScreenshot return a stale frame.
await send("Page.bringToFront");
await new Promise((res) => setTimeout(res, 400));
const r = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: false });
if (!r.result?.data) throw new Error("no screenshot data: " + JSON.stringify(r.error ?? r));
fs.mkdirSync(path.dirname(out), { recursive: true });
fs.writeFileSync(out, Buffer.from(r.result.data, "base64"));
console.log("saved", out, fs.statSync(out).size, "bytes");
ws.close();
