import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import test from "node:test";

const require = createRequire(import.meta.url);
const { XMLParser, XMLValidator } = require("fast-xml-parser");

test("RSS uses the integrity-pinned upstream XML validator security fix", async () => {
  const lock = JSON.parse(await readFile(new URL("../package-lock.json", import.meta.url), "utf8"));
  const resolutions = Object.entries(lock.packages).filter(([path]) => path.endsWith("/fast-xml-parser"));
  assert.notEqual(resolutions.length, 0);
  for (const [path, metadata] of resolutions) {
    assert.equal(metadata.version, "5.12.1", path);
    assert.equal(metadata.integrity, "sha512-wR8dO/fx+z8C5exuem1e7BKOWvjsuzvjS/tvA/Xu3Z1zQqJGcXrPzXbcAiaMgp2KjreEROcTkmnnisrcmJ2hYQ==", path);
  }
  const rssRequire = createRequire(require.resolve("@astrojs/rss"));
  assert.equal(rssRequire.resolve("fast-xml-parser"), require.resolve("fast-xml-parser"));
});

test("GHSA-7cfw-w2rf-f3jc validator attacks finish in a bounded child process", () => {
  // A regressed synchronous validator must never stall the test runner itself.
  const script = `
    const assert = require("node:assert/strict");
    const { XMLParser, XMLValidator } = require(${JSON.stringify(require.resolve("fast-xml-parser"))});
    for (const whitespace of [" ", "\\t", "\\n"]) {
      const xml = "<a " + whitespace.repeat(200000) + "=>";
      assert.notEqual(XMLValidator.validate(xml), true);
      assert.throws(() => new XMLParser().parse(xml, true));
    }
  `;
  const child = spawnSync(process.execPath, ["-e", script], { encoding: "utf8", timeout: 5000, windowsHide: true });
  assert.ifError(child.error);
  assert.equal(child.status, 0, child.stderr);
});

test("XML validation still accepts RSS and rejects malformed attributes", () => {
  const xml = '<rss version="2.0"><channel><title>fabio</title></channel></rss>';
  assert.equal(XMLValidator.validate(xml), true);
  assert.equal(new XMLParser().parse(xml, true).rss.channel.title, "fabio");
  const result = XMLValidator.validate("<a   =  b></a>");
  assert.equal(result.err.code, "InvalidAttr");
});
