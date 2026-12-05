#!/usr/bin/env node

import { spawnSync } from "node:child_process";
import { performance } from "node:perf_hooks";
import { fileURLToPath } from "node:url";
import { dirname, resolve } from "node:path";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const options = parseOptions(process.argv.slice(2));

if (options.help) {
  printHelp();
  process.exit(0);
}

const plan = options.changedOnly ? planChangedOnlyRun() : { frontend: true, rust: true, docker: true, reason: "tam yerel CI" };
const steps = [];

if (plan.frontend) {
  steps.push(
    { label: "Frontend typecheck", command: npmCommand(), args: ["run", "typecheck"] },
    { label: "Frontend test", command: npmCommand(), args: ["test"] },
    { label: "Frontend build", command: npmCommand(), args: ["run", "build"] },
  );
}

if (plan.rust) {
  steps.push(
    { label: "Yerel Rust testleri", command: "cargo", args: ["test", "--workspace", "-j", "1"] },
    { label: "Yerel Rust Clippy", command: "cargo", args: ["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"] },
  );
}

if (plan.docker && !options.skipDocker) {
  steps.push({ label: "Docker daemon kontrolü", command: "docker", args: ["info"], dockerPreflight: true });
  steps.push({
    label: "Linux Docker Rust CI",
    command: "docker",
    args: [
      "compose",
      "run",
      "--rm",
      "dev",
      "sh",
      "-c",
      "cargo test --workspace -j 1 && cargo clippy --workspace --all-targets -- -D warnings",
    ],
  });
}

console.log(`\nColdShelf yerel CI: ${plan.reason}.`);
if (plan.docker && options.skipDocker) {
  console.log("[ATLANDI] Linux Docker CI (--skip-docker).");
}
if (steps.length === 0) {
  console.log("[BAŞARILI] Ağır build/test adımları gerekmiyor.");
  process.exit(0);
}

for (const [index, step] of steps.entries()) {
  runStep(step, index + 1, steps.length);
}

console.log(`\n[BAŞARILI] Yerel CI tamamlandı (${steps.length} adım).`);

function parseOptions(args) {
  const parsed = { changedOnly: false, skipDocker: false, help: false };

  for (const arg of args) {
    if (arg === "--changed-only") {
      parsed.changedOnly = true;
    } else if (arg === "--skip-docker") {
      parsed.skipDocker = true;
    } else if (arg === "--help" || arg === "-h") {
      parsed.help = true;
    } else {
      console.error(`[HATA] Bilinmeyen parametre: ${arg}`);
      printHelp();
      process.exit(2);
    }
  }

  return parsed;
}

function printHelp() {
  console.log(`Kullanım: node scripts/ci-local.mjs [--changed-only] [--skip-docker]

Önce Frontend, sonra yerel Rust ve son olarak Linux Docker CI kontrollerini çalıştırır.
İlk başarısız komutta sıfır olmayan çıkış koduyla durur.

  --changed-only  Push kapsamındaki değişikliklere göre ağır adımları seçer.
  --skip-docker   Docker daemon kontrolünü ve Linux Docker CI adımını atlar.
  --help, -h      Bu yardımı gösterir.`);
}

function npmCommand() {
  return "npm";
}

function planChangedOnlyRun() {
  const files = changedFiles();
  if (files.length === 0) {
    return { frontend: false, rust: false, docker: false, reason: "push kapsamındaki değişiklik yok" };
  }

  const list = files.map((file) => `  - ${file}`).join("\n");
  console.log(`\nPush kapsamındaki değişen dosyalar:\n${list}`);

  if (files.every((file) => file.toLowerCase().endsWith(".md"))) {
    return { frontend: false, rust: false, docker: false, reason: "yalnızca Markdown değişikliği" };
  }

  if (files.every((file) => file.startsWith("src/"))) {
    return { frontend: true, rust: false, docker: false, reason: "yalnızca frontend değişikliği" };
  }

  const hasRustChange = files.some(
    (file) =>
      file.startsWith("crates/") ||
      file.startsWith("src-tauri/") ||
      /(^|\/)Cargo\.[^/]+$/i.test(file),
  );

  if (hasRustChange) {
    return { frontend: true, rust: true, docker: true, reason: "Rust çalışma alanı değişikliği" };
  }

  return { frontend: true, rust: true, docker: true, reason: "tam doğrulama gerektiren karışık veya ortak dosya değişikliği" };
}

function changedFiles() {
  const upstream = spawnSync("git", ["diff", "--name-only", "@{u}..HEAD"], {
    cwd: root,
    encoding: "utf8",
  });
  let result = upstream;
  let range = "@{u}..HEAD";

  if (upstream.status !== 0) {
    const fallback = spawnSync("git", ["diff", "--name-only", "HEAD~1..HEAD"], {
      cwd: root,
      encoding: "utf8",
    });
    result = fallback;
    range = "HEAD~1..HEAD";
    if (fallback.status === 0) {
      console.log("[BİLGİ] Upstream bulunamadı; değişiklik kapsamı HEAD~1..HEAD kullanılarak belirlendi.");
    }
  }

  if (result.error || result.status !== 0) {
    const details = (result.stderr || result.error?.message || "bilinmeyen Git hatası").trim();
    console.error(
      `[HATA] Değişen dosyalar belirlenemedi (${range}).\n[ERROR] Could not determine changed files.\n${details}`,
    );
    process.exit(result.status && result.status > 0 ? result.status : 1);
  }

  return result.stdout
    .split(/\r?\n/)
    .map((file) => file.trim())
    .filter(Boolean)
    .map((file) => file.replaceAll("\\", "/"));
}

function runStep(step, index, total) {
  const startedAt = performance.now();
  console.log(`\n[${index}/${total}] ${step.label}`);
  console.log(`> ${formatCommand(step.command, step.args)}`);

  const usesWindowsNpmShell = process.platform === "win32" && step.command === "npm";
  const spawnOptions = {
    cwd: root,
    stdio: "inherit",
    env: process.env,
    shell: usesWindowsNpmShell,
  };
  const result = usesWindowsNpmShell
    ? spawnSync(formatCommand(step.command, step.args), spawnOptions)
    : spawnSync(step.command, step.args, spawnOptions);
  const duration = formatDuration(performance.now() - startedAt);

  if (result.error) {
    console.error(`\n[HATA] ${step.label} çalıştırılamadı (${duration}): ${result.error.message}`);
    if (step.dockerPreflight) {
      printDockerUnavailable();
    }
    process.exit(1);
  }

  if (result.status !== 0) {
    console.error(`\n[BAŞARISIZ] ${step.label} (${duration}), çıkış kodu: ${result.status ?? 1}`);
    if (step.dockerPreflight) {
      printDockerUnavailable();
    }
    process.exit(result.status && result.status > 0 ? result.status : 1);
  }

  console.log(`[BAŞARILI] ${step.label} (${duration})`);
}

function printDockerUnavailable() {
  console.error(
    "[HATA] Docker daemon çalışmıyor veya Docker kullanılamıyor. Docker Desktop'ı/daemon'ı başlatın ya da --skip-docker kullanın.\n" +
      "[ERROR] Docker daemon is not running or Docker is unavailable. Start Docker Desktop/the daemon or use --skip-docker.",
  );
}

function formatDuration(milliseconds) {
  if (milliseconds < 1000) return `${Math.round(milliseconds)} ms`;
  const seconds = milliseconds / 1000;
  if (seconds < 60) return `${seconds.toFixed(1)} s`;
  const minutes = Math.floor(seconds / 60);
  return `${minutes} dk ${(seconds - minutes * 60).toFixed(1)} sn`;
}

function formatCommand(command, args) {
  return [command, ...args].map((part) => (/\s/.test(part) ? JSON.stringify(part) : part)).join(" ");
}
