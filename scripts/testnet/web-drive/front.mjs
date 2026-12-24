// TLS front for TESTNET sign-in: https://orbitra.127.0.0.1.nip.io:3443 -> the web server on 3000.
// Run it from a directory holding a self-signed cert.pem and key.pem (never commit them).
import fs from "node:fs"; import http from "node:http"; import https from "node:https"; import net from "node:net";
const s = https.createServer({ key: fs.readFileSync("key.pem"), cert: fs.readFileSync("cert.pem") }, (req, res) => {
  const up = http.request({ host: "127.0.0.1", port: 3000, method: req.method, path: req.url, headers: { ...req.headers, "x-forwarded-proto": "https" } }, (r) => { res.writeHead(r.statusCode, r.headers); r.pipe(res); });
  up.on("error", () => res.writableEnded || res.writeHead(502).end());
  res.on("close", () => up.destroy());
  req.pipe(up);
});
s.on("upgrade", (req, sock, head) => {
  const up = net.connect(3000, "127.0.0.1", () => { up.write(`${req.method} ${req.url} HTTP/1.1\r\n` + Object.entries(req.headers).map(([k, v]) => `${k}: ${v}`).join("\r\n") + "\r\n\r\n"); up.write(head); sock.pipe(up); up.pipe(sock); });
  up.on("error", () => sock.destroy()); sock.on("error", () => up.destroy());
});
s.listen(3443, "127.0.0.1", () => console.log("front https://orbitra.127.0.0.1.nip.io:3443"));
