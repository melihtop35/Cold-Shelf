import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { afterEach, test } from "node:test";
import { fileURLToPath } from "node:url";

const script = resolve(dirname(fileURLToPath(import.meta.url)), "bump-version.mjs");
const roots = [];

function fixture() {
  const root = mkdtempSync(join(tmpdir(), "coldshelf-version-test-"));
  roots.push(root);
  const files = {
    "package.json": JSON.stringify({ name: "coldshelf", version: "0.2.3" }, null, 2),
    "package-lock.json": JSON.stringify({
      name: "coldshelf",
      version: "0.2.3",
      packages: { "": { name: "coldshelf", version: "0.2.3" }, "node_modules/example": { version: "9.0.0" } },
    }, null, 2),
    "Cargo.toml": '[workspace]\nmembers = ["crates/core", "src-tauri"]\n\n[workspace.package]\nversion = "0.2.3"\nedition = "2021"\n',
    "Cargo.lock": '[[package]]\nname = "core-app"\nversion = "0.2.3"\n\n[[package]]\nname = "tauri-app"\nversion = "0.2.3"\n\n[[package]]\nname = "example"\nversion = "9.0.0"\n',
    "crates/core/Cargo.toml": '[package]\nname = "core-app"\nversion.workspace = true\n',
    "src-tauri/Cargo.toml": '[package]\nname = "tauri-app"\nversion.workspace = true\n',
    "src-tauri/tauri.conf.json": JSON.stringify({ version: "0.2.3", plugins: { updater: { pubkey: "unchanged" } } }, null, 2),
  };
  for (const [file, text] of Object.entries(files)) {
    const path = join(root, file);
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, `${text}\n`);
  }
  return root;
}

afterEach(() => {
  for (const root of roots.splice(0)) rmSync(root, { recursive: true });
});

for (const [kind, expected] of [["patch", "0.2.4"], ["minor", "0.3.0"], ["major", "1.0.0"]]) {
  test(`${kind} updates every workspace version without modifying dependency versions`, () => {
    const root = fixture();
    execFileSync(process.execPath, [script, kind], { cwd: root });
    const read = (file) => readFileSync(join(root, file), "utf8");
    const lock = JSON.parse(read("package-lock.json"));
    assert.equal(JSON.parse(read("package.json")).version, expected);
    assert.equal(lock.version, expected);
    assert.equal(lock.packages[""].version, expected);
    assert.equal(lock.packages["node_modules/example"].version, "9.0.0");
    const config = JSON.parse(read("src-tauri/tauri.conf.json"));
    assert.equal(config.version, expected);
    assert.equal(config.plugins.updater.pubkey, "unchanged");
    assert.match(read("Cargo.toml"), new RegExp(`version = "${expected.replaceAll(".", "\\.")}"`));
    assert.equal((read("Cargo.lock").match(new RegExp(`version = "${expected.replaceAll(".", "\\.")}"`, "g")) ?? []).length, 2);
    assert.match(read("Cargo.lock"), /name = "example"\nversion = "9\.0\.0"/);
  });
}

test("refuses inconsistent versions before changing any files", () => {
  const root = fixture();
  const configPath = join(root, "src-tauri", "tauri.conf.json");
  writeFileSync(configPath, '{"version":"0.1.0"}\n');
  const packagePath = join(root, "package.json");
  const before = readFileSync(packagePath, "utf8");
  const result = spawnSync(process.execPath, [script, "patch"], { cwd: root, encoding: "utf8" });
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /inconsistent/);
  assert.equal(readFileSync(packagePath, "utf8"), before);
});

test("refuses an inconsistent Cargo lockfile before changing any files", () => {
  const root = fixture();
  const lockPath = join(root, "Cargo.lock");
  const badLock = readFileSync(lockPath, "utf8").replace('name = "tauri-app"\nversion = "0.2.3"', 'name = "tauri-app"\nversion = "0.1.0"');
  writeFileSync(lockPath, badLock);
  const packagePath = join(root, "package.json");
  const before = readFileSync(packagePath, "utf8");
  const result = spawnSync(process.execPath, [script, "minor"], { cwd: root, encoding: "utf8" });
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /Cargo\.lock version for tauri-app is inconsistent/);
  assert.equal(readFileSync(lockPath, "utf8"), badLock);
  assert.equal(readFileSync(packagePath, "utf8"), before);
});

test("rejects unknown bump types without changing files", () => {
  const root = fixture();
  const path = join(root, "package.json");
  const before = readFileSync(path, "utf8");
  const result = spawnSync(process.execPath, [script, "invalid"], { cwd: root, encoding: "utf8" });
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /Usage/);
  assert.equal(readFileSync(path, "utf8"), before);
});

test("set updates every workspace version to explicit target without modifying dependencies", () => {
  const root = fixture();
  execFileSync(process.execPath, [script, "set", "0.50.0"], { cwd: root });
  const read = (file) => readFileSync(join(root, file), "utf8");
  const lock = JSON.parse(read("package-lock.json"));
  assert.equal(JSON.parse(read("package.json")).version, "0.50.0");
  assert.equal(lock.version, "0.50.0");
  assert.equal(lock.packages[""].version, "0.50.0");
  assert.equal(lock.packages["node_modules/example"].version, "9.0.0");
  assert.equal(JSON.parse(read("src-tauri/tauri.conf.json")).version, "0.50.0");
  assert.match(read("Cargo.toml"), /version = "0\.50\.0"/);
  assert.equal((read("Cargo.lock").match(/version = "0\.50\.0"/g) ?? []).length, 2);
});

test("set rejects non-semver target versions without changing files", () => {
  const root = fixture();
  const path = join(root, "package.json");
  const before = readFileSync(path, "utf8");
  const result = spawnSync(process.execPath, [script, "set", "0.50"], { cwd: root, encoding: "utf8" });
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /stable x\.y\.z version/);
  assert.equal(readFileSync(path, "utf8"), before);
});
