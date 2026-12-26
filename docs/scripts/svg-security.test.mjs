import assert from "node:assert/strict";
import { createRequire } from "node:module";
import test from "node:test";
import { optimize } from "svgo";

const require = createRequire(import.meta.url);
const svgoRequire = createRequire(require.resolve("svgo"));

test("SVGO and its selector engine resolve the same patched CSS parser", () => {
  const selectorRequire = createRequire(svgoRequire.resolve("css-select"));
  assert.equal(selectorRequire.resolve("css-what"), svgoRequire.resolve("css-what"));
  assert.equal(svgoRequire("css-what/package.json").version, "8.1.0");

  const { parse, stringify } = svgoRequire("css-what");
  const selector = String.raw`g:is(.front, #back\,left) > path`;
  assert.equal(stringify(parse(selector)), selector);
});

test("SVGO inlines stylesheet rules through its ESM and CommonJS entry points", () => {
  const svg = `<svg viewBox="0 0 4 4">
    <style>g.mark > path { fill: red }</style>
    <g class="mark"><path d="M0 0h4v4H0z"/></g>
    <path d="M1 1h2v2H1z"/>
  </svg>`;
  const options = { plugins: ["inlineStyles", "convertStyleToAttrs"] };
  const { data } = optimize(svg, options);
  assert.match(data, /<path d="M0 0h4v4H0z" fill="red"\/>/);
  assert.match(data, /<path d="M1 1h2v2H1z"\/>/);
  assert.doesNotMatch(data, /<style>/);
  assert.equal(require("svgo").optimize(svg, options).data, data);
});
