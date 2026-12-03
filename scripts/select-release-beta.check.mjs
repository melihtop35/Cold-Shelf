import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import test from "node:test";

const script = fileURLToPath(new URL("./select-release-beta.mjs", import.meta.url));

function select(version, pages) {
  return spawnSync(process.execPath, [script, version], {
    input: JSON.stringify(pages),
    encoding: "utf8",
  });
}

test("selects the highest numbered published beta across pages for the exact version", () => {
  const result = select("0.32.0", [
    [
      { tag_name: "v0.32.0-beta.9", draft: false, prerelease: true },
      { tag_name: "v0.32.0-beta.99", draft: true, prerelease: true },
      { tag_name: "v0.32.0-beta.100", draft: false, prerelease: false },
    ],
    [
      { tag_name: "v0.32.0-beta.10", draft: false, prerelease: true },
      { tag_name: "v0.32.1-beta.50", draft: false, prerelease: true },
      { tag_name: "v0.32.0-beta.010", draft: false, prerelease: true },
    ],
  ]);
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout.trim(), "v0.32.0-beta.10");
});

test("fails explicitly if no matching published beta exists", () => {
  const result = select("0.32.0", [[
    { tag_name: "v0.32.0-beta.1", draft: true, prerelease: true },
  ]]);
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /No published beta release found for 0\.32\.0/);
});

test("rejects malformed versions and release responses", () => {
  assert.notEqual(select("0.32.0-beta.1", [[]]).status, 0);
  assert.notEqual(select("0.32.0", {}).status, 0);
});
