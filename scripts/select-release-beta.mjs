import { readFileSync } from "node:fs";

const version = process.argv[2];
if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version ?? "")) {
  throw new Error("package.json must contain a stable version such as 1.2.3");
}

const pages = JSON.parse(readFileSync(0, "utf8"));
if (!Array.isArray(pages) || !pages.every(Array.isArray)) {
  throw new Error("GitHub releases response has an unexpected format");
}

const prefix = `v${version}-beta.`;
let selected;
for (const release of pages.flat()) {
  if (release.draft !== false || release.prerelease !== true || typeof release.tag_name !== "string") {
    continue;
  }
  if (!release.tag_name.startsWith(prefix)) continue;
  const number = release.tag_name.slice(prefix.length);
  if (!/^(0|[1-9]\d*)$/.test(number)) continue;
  if (!selected || BigInt(number) > selected.number) {
    selected = { tag: release.tag_name, number: BigInt(number) };
  }
}

if (!selected) {
  throw new Error(`No published beta release found for ${version}; provide a beta tag or publish a beta first`);
}

console.log(selected.tag);
