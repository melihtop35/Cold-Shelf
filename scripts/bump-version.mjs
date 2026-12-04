import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const root = process.cwd();
const files = [
  "package.json",
  "package-lock.json",
  "Cargo.toml",
  "Cargo.lock",
  "src-tauri/tauri.conf.json",
];
const contents = new Map(files.map((file) => [file, readFileSync(join(root, file), "utf8")]));

function replaceOnce(text, pattern, replacement, description) {
  const matches = [...text.matchAll(new RegExp(pattern.source, `${pattern.flags.replace("g", "")}g`))];
  if (matches.length !== 1) throw new Error(`Expected exactly one ${description}, found ${matches.length}`);
  return text.replace(pattern, replacement);
}

function bump() {
  const kind = process.argv[2];
  const explicitTarget = process.argv[3];
  const validUsage =
    (process.argv.length === 3 && ["patch", "minor", "major"].includes(kind)) ||
    (process.argv.length === 4 && kind === "set");
  if (!validUsage) {
    throw new Error("Usage: node scripts/bump-version.mjs <patch|minor|major|set <x.y.z>>");
  }

  const pkg = JSON.parse(contents.get("package.json"));
  const lock = JSON.parse(contents.get("package-lock.json"));
  const config = JSON.parse(contents.get("src-tauri/tauri.conf.json"));
  const version = pkg.version;
  const match = typeof version === "string" && /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.exec(version);
  if (!match) throw new Error("package.json version must be a stable x.y.z version");
  if (lock.version !== version || lock.packages?.[""]?.version !== version || config.version !== version) {
    throw new Error("Package and Tauri versions are inconsistent; fix them before bumping");
  }

  let next;
  if (kind === "set") {
    if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(explicitTarget ?? "")) {
      throw new Error("Target version must be a stable x.y.z version");
    }
    next = explicitTarget;
  } else {
    const parts = match.slice(1).map(Number);
    if (parts.some((part) => !Number.isSafeInteger(part))) throw new Error("Version component is too large");
    const index = { major: 0, minor: 1, patch: 2 }[kind];
    if (parts[index] === Number.MAX_SAFE_INTEGER) throw new Error("Version component is too large to increment");
    parts[index] += 1;
    for (let i = index + 1; i < parts.length; i += 1) parts[i] = 0;
    next = parts.join(".");
  }

  let cargo = contents.get("Cargo.toml");
  const workspace = cargo.match(/^\[workspace\.package\][ \t]*\r?\n([\s\S]*?)(?=^\[|\s*$)/m);
  if (!workspace) throw new Error("Missing [workspace.package] in Cargo.toml");
  const workspaceVersion = workspace[1].match(/^version\s*=\s*"([^"]+)"[ \t]*$/m);
  if (!workspaceVersion || workspaceVersion[1] !== version) throw new Error("Cargo workspace version is inconsistent");
  cargo = cargo.replace(workspace[0], workspace[0].replace(/^version(\s*=\s*)"[^"]+"[ \t]*$/m, `version$1"${next}"`));

  const members = cargo.match(/^\s*members\s*=\s*\[([^\]]*)\]/m);
  if (!members) throw new Error("Missing Cargo workspace members");
  const memberPaths = [...members[1].matchAll(/"([^"]+)"/g)].map((item) => item[1]);
  if (!memberPaths.length) throw new Error("Cargo workspace has no members");
  let cargoLock = contents.get("Cargo.lock");
  for (const member of memberPaths) {
    const manifest = readFileSync(join(root, member, "Cargo.toml"), "utf8");
    const name = manifest.match(/^\[package\][ \t]*\r?\n[\s\S]*?^name\s*=\s*"([^"]+)"[ \t]*$/m)?.[1];
    if (!name || !/^version\.workspace\s*=\s*true\s*$/m.test(manifest)) {
      throw new Error(`Workspace package ${member} must inherit its version`);
    }
    const escapedName = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const entry = new RegExp(`(^\\[\\[package\\]\\]\\r?\\nname = "${escapedName}"\\r?\\nversion = ")([^"]+)(")`, "m");
    const found = cargoLock.match(entry);
    if (!found || found[2] !== version) throw new Error(`Cargo.lock version for ${name} is inconsistent`);
    cargoLock = replaceOnce(cargoLock, entry, `$1${next}$3`, `Cargo.lock entry for ${name}`);
  }

  const versionLine = /^(  "version":\s*")([^"]+)(")/m;
  const jsonVersion = (text) => replaceOnce(text, versionLine, `$1${next}$3`, "top-level JSON version");
  const lockRoot = /("":\s*\{\s*"name":\s*"[^"]+",\s*"version":\s*")([^"]+)(")/;
  const nextLock = replaceOnce(jsonVersion(contents.get("package-lock.json")), lockRoot, `$1${next}$3`, "lockfile root package version");

  const updated = new Map([
    ["package.json", jsonVersion(contents.get("package.json"))],
    ["package-lock.json", nextLock],
    ["Cargo.toml", cargo],
    ["Cargo.lock", cargoLock],
    ["src-tauri/tauri.conf.json", jsonVersion(contents.get("src-tauri/tauri.conf.json"))],
  ]);
  for (const [file, text] of updated) writeFileSync(join(root, file), text);
  console.log(`Updated workspace version: ${version} -> ${next}`);
}

try {
  bump();
} catch (error) {
  console.error(`Version update failed: ${error.message}`);
  process.exitCode = 1;
}
