#!/usr/bin/env node
/**
 * Zero-dependency headless Chromium/Edge Visual QA runner for ColdShelf.
 *
 * Captures screenshots across Desktop and Console views at 1440, 1024, 800,
 * and 390 px widths in EN + long-text locales (TR, DE) and asserts Phase 2.31
 * layout, overflow, contrast, alignment, and HUD non-overlap checks.
 */

import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const outDir = path.join(root, "test-results", "visual-qa");

function findBrowserExecutable() {
  const envPath = process.env.CHROME_PATH || process.env.EDGE_PATH;
  if (envPath && fs.existsSync(envPath)) return envPath;

  const candidates =
    process.platform === "win32"
      ? [
          "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
          "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
          "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
          "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
        ]
      : process.platform === "darwin"
        ? [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
          ]
        : [
            "/usr/bin/google-chrome",
            "/usr/bin/chromium",
            "/usr/bin/chromium-browser",
            "/usr/bin/microsoft-edge",
          ];

  for (const candidate of candidates) {
    if (fs.existsSync(candidate)) return candidate;
  }
  return null;
}

function getFreePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.listen(0, "127.0.0.1", () => {
      const addr = server.address();
      if (!addr || typeof addr === "string") {
        server.close(() => reject(new Error("Could not allocate free port")));
        return;
      }
      const port = addr.port;
      server.close(() => resolve(port));
    });
    server.on("error", reject);
  });
}

async function waitForHttp(url, timeoutMs = 30_000) {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    try {
      const res = await fetch(url);
      if (res.ok) return;
    } catch {
      // retry
    }
    await new Promise((r) => setTimeout(r, 250));
  }
  throw new Error(`Timed out waiting for ${url}`);
}

class CdpClient {
  constructor(wsUrl) {
    this.wsUrl = wsUrl;
    this.ws = null;
    this.nextId = 1;
    this.pending = new Map();
  }

  async connect() {
    this.ws = new WebSocket(this.wsUrl);
    await new Promise((resolve, reject) => {
      const onOpen = () => {
        cleanup();
        resolve();
      };
      const onError = (err) => {
        cleanup();
        reject(err instanceof Error ? err : new Error(String(err)));
      };
      const cleanup = () => {
        this.ws.removeEventListener("open", onOpen);
        this.ws.removeEventListener("error", onError);
      };
      this.ws.addEventListener("open", onOpen);
      this.ws.addEventListener("error", onError);
    });
    this.ws.addEventListener("message", (event) => {
      const msg = JSON.parse(String(event.data));
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(`${msg.error.code}: ${msg.error.message}`));
        else resolve(msg.result);
      }
    });
  }

  send(method, params = {}, timeoutMs = 20_000) {
    return new Promise((resolve, reject) => {
      const id = this.nextId++;
      const timer = setTimeout(() => {
        if (this.pending.has(id)) {
          this.pending.delete(id);
          reject(new Error(`CDP timeout after ${timeoutMs}ms: ${method}`));
        }
      }, timeoutMs);
      this.pending.set(id, {
        resolve: (val) => {
          clearTimeout(timer);
          resolve(val);
        },
        reject: (err) => {
          clearTimeout(timer);
          reject(err);
        },
      });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  close() {
    if (this.ws && this.ws.readyState < 2) {
      this.ws.close();
    }
  }
}

async function runChecks(cdp, scenario) {
  const result = await cdp.send("Runtime.evaluate", {
    returnByValue: true,
    awaitPromise: true,
    expression: `(() => {
      const scenario = ${JSON.stringify(scenario)};
      const failures = [];
      const warnings = [];

      function parseRgba(str) {
        const m = String(str).match(/rgba?\\((\\d+(?:\\.\\d+)?),\\s*(\\d+(?:\\.\\d+)?),\\s*(\\d+(?:\\.\\d+)?)(?:,\\s*(\\d+(?:\\.\\d+)?))?\\)/i);
        if (!m) return null;
        return [Number(m[1]), Number(m[2]), Number(m[3]), m[4] === undefined ? 1 : Number(m[4])];
      }
      function blend(fg, bg) {
        const a = fg[3];
        return [
          fg[0] * a + bg[0] * (1 - a),
          fg[1] * a + bg[1] * (1 - a),
          fg[2] * a + bg[2] * (1 - a),
          1,
        ];
      }
      function getEffectiveBg(el) {
        let cur = el;
        const layers = [];
        while (cur && cur.nodeType === 1) {
          const bg = parseRgba(getComputedStyle(cur).backgroundColor);
          if (bg && bg[3] > 0) {
            layers.push(bg);
            if (bg[3] >= 0.99) break;
          }
          cur = cur.parentElement;
        }
        let color = [9, 10, 13, 1];
        for (let i = layers.length - 1; i >= 0; i--) {
          color = blend(layers[i], color);
        }
        return color;
      }
      function luminance(rgb) {
        const ch = rgb.slice(0, 3).map((v) => {
          const s = v / 255;
          return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
        });
        return 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2];
      }
      function contrast(fg, bg) {
        const l1 = luminance(fg);
        const l2 = luminance(bg);
        return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
      }

      // 1. Horizontal overflow
      const overflowX = document.documentElement.scrollWidth - window.innerWidth;
      if (overflowX > 1) {
        failures.push(\`Horizontal overflow: scrollWidth=\${document.documentElement.scrollWidth} > innerWidth=\${window.innerWidth}\`);
      }

      // 2. Top nav checks (Desktop)
      if (scenario.mode === "desktop") {
        const nav = document.querySelector('[data-cs-part="topbar-nav"]');
        const header = document.querySelector('[data-cs-part="topbar"]');
        if (nav && header) {
          const tabs = Array.from(nav.querySelectorAll('[data-cs-part="topbar-tab"]'));
          const prevBtn = nav.querySelector('button:first-child');
          const nextBtn = nav.querySelector('button:last-child');
          if (tabs.length >= 4 && scenario.width >= 640 && prevBtn && nextBtn) {
            const pRect = prevBtn.getBoundingClientRect();
            const nRect = nextBtn.getBoundingClientRect();
            const tRect = tabs[0].getBoundingClientRect();
            if (pRect.width > 0 && Math.abs(pRect.top - tRect.top) > 8) {
              failures.push(\`Top nav prev chip misaligned vertically: prevTop=\${pRect.top.toFixed(1)}, tabTop=\${tRect.top.toFixed(1)}\`);
            }
            if (nRect.width > 0 && Math.abs(nRect.top - tRect.top) > 8) {
              failures.push(\`Top nav next chip wrapped to another row: nextTop=\${nRect.top.toFixed(1)}, tabTop=\${tRect.top.toFixed(1)}\`);
            }
          }
          const hRect = header.getBoundingClientRect();
          if (scenario.width >= 1024 && hRect.height > 76) {
            failures.push(\`Desktop header too tall (likely wrapped): \${hRect.height.toFixed(1)}px\`);
          }
          if (scenario.width === 800 && hRect.height > 120) {
            failures.push(\`Header at 800px wrapped to 3+ rows: \${hRect.height.toFixed(1)}px\`);
          }
          // Contrast on inactive tabs & nav hints
          for (const tab of tabs) {
            if (tab.getAttribute("aria-current") === "page") continue;
            const fg = parseRgba(getComputedStyle(tab).color);
            const bg = getEffectiveBg(tab);
            if (fg) {
              const ratio = contrast(blend(fg, bg), bg);
              if (ratio < 4.5) {
                failures.push(\`Inactive tab "\${tab.textContent?.trim()}" contrast \${ratio.toFixed(2)} < 4.5\`);
              }
            }
          }
          for (const chip of [prevBtn, nextBtn].filter(Boolean)) {
            const r = chip.getBoundingClientRect();
            if (r.width === 0) continue;
            const fg = parseRgba(getComputedStyle(chip).color);
            const bg = getEffectiveBg(chip);
            if (fg) {
              const ratio = contrast(blend(fg, bg), bg);
              if (ratio < 4.5) {
                failures.push(\`Nav chip "\${chip.textContent?.trim()}" contrast \${ratio.toFixed(2)} < 4.5\`);
              }
            }
          }
        }
        // Footer contrast
        const footer = document.querySelector('[data-cs-part="hud-footer"]');
        if (footer) {
          const fg = parseRgba(getComputedStyle(footer).color);
          const bg = getEffectiveBg(footer);
          if (fg) {
            const ratio = contrast(blend(fg, bg), bg);
            if (ratio < 4.5) {
              failures.push(\`HUD footer text contrast \${ratio.toFixed(2)} < 4.5\`);
            }
          }
        }
      }

      // 3. Library checks
      if (scenario.view === "library") {
        const statCards = Array.from(document.querySelectorAll('[data-cs-part="library-stat-card"]'));
        for (const card of statCards) {
          const val = card.querySelector('p.text-xl');
          if (val) {
            const vr = val.getBoundingClientRect();
            if (vr.height > 40) {
              failures.push(\`Stat value "\${val.textContent?.trim()}" wrapped vertically: \${vr.height.toFixed(1)}px\`);
            }
          }
          const caption = card.querySelectorAll('p')[1];
          if (caption && caption.scrollWidth > caption.clientWidth + 2) {
            failures.push(\`Stat caption clipped horizontally: "\${caption.textContent?.trim()}"\`);
          }
        }
        const shelfBadges = Array.from(document.querySelectorAll('[data-testid="card-shelf-badge"]'));
        for (const badge of shelfBadges) {
          const br = badge.getBoundingClientRect();
          if (br.height > 26) {
            failures.push(\`Shelf badge wrapped to 2 lines: \${br.height.toFixed(1)}px ("\${badge.textContent?.trim()}")\`);
          }
        }
        const sublines = Array.from(document.querySelectorAll('[data-testid="card-subline"]'));
        for (const sub of sublines) {
          const sizeSpan = sub.querySelector('span:nth-child(2)');
          if (sizeSpan && sizeSpan.scrollWidth > sizeSpan.clientWidth + 2) {
            failures.push(\`Card subline size truncated: "\${sizeSpan.textContent?.trim()}"\`);
          }
        }
        const filterBox = document.querySelector('[data-cs-part="library-filters"]');
        const bulkBtn = document.querySelector('[data-cs-part="library-bulk-btn"]');
        if (filterBox && bulkBtn && !filterBox.contains(bulkBtn)) {
          failures.push("Bulk edit button is not grouped inside library filter toolbar");
        }
        const personalBar = document.querySelector('[data-cs-part="library-personal-filters"]');
        if (personalBar) {
          const ctrls = Array.from(personalBar.querySelectorAll('label, select, input[type="text"], input:not([type]), [data-cs-part="library-bulk-btn"]'))
            .filter((el) => {
              const r = el.getBoundingClientRect();
              return r.width > 0 && r.height > 0;
            });
          const heights = ctrls.map((el) => el.getBoundingClientRect().height);
          if (heights.length >= 2) {
            const diff = Math.max(...heights) - Math.min(...heights);
            if (diff > 3) {
              failures.push(\`Personal filter controls have mismatched heights: diff=\${diff.toFixed(1)}px\`);
            }
          }
        }
        if (scenario.width >= 1024) {
          const showcase = document.querySelector('[data-testid="hero-showcase-frame"]');
          if (!showcase || showcase.getBoundingClientRect().width < 100) {
            failures.push("Library hero showcase artwork frame missing or collapsed at desktop width");
          }
        }
      }

      // 4. Print Studio checks
      if (scenario.view === "print") {
        const svg = document.querySelector('svg[aria-label]');
        if (!svg) {
          failures.push("Print Studio 2D SVG canvas not found");
        } else {
          const rects = Array.from(svg.querySelectorAll('rect')).map((r) => ({
            fill: r.getAttribute('fill'),
            x: Number(r.getAttribute('x')),
            w: Number(r.getAttribute('width')),
            h: Number(r.getAttribute('height')),
            slot: r.getAttribute('data-image-slot'),
          }));
          const darkPanels = rects.filter((r) => r.fill && r.fill !== '#FCFCFA' && r.fill !== 'none' && r.fill !== 'transparent' && r.w > 40 && r.h > 80);
          if (darkPanels.length < 2) {
            failures.push(\`Print Studio flat sheet missing rendered panels (found \${darkPanels.length})\`);
          }
          const coverSlot = rects.find((r) => r.slot === 'cover');
          if (!coverSlot) {
            failures.push("Print Studio cover interactive slot missing");
          } else {
            const matchingPanel = darkPanels.find((p) => Math.abs(p.x - coverSlot.x) <= 2 && Math.abs(p.w - coverSlot.w) <= 2);
            if (!matchingPanel) {
              failures.push(\`Cover slot x=\${coverSlot.x} w=\${coverSlot.w} does not align with rendered front panel\`);
            }
          }
        }
        const status = document.querySelector('[data-testid="canvas-framing-status"]');
        if (status) {
          const sr = status.getBoundingClientRect();
          const bar = status.parentElement;
          const hint = bar?.querySelector('span:first-child');
          if (hint) {
            const hr = hint.getBoundingClientRect();
            const sameRow = Math.abs(hr.top - sr.top) < 12;
            const overlapsX = hr.right > sr.left + 1 && hr.left < sr.right;
            if (sameRow && overlapsX) {
              failures.push(\`Print Studio hint overlaps zoom readout: hintRight=\${hr.right.toFixed(1)}, readoutLeft=\${sr.left.toFixed(1)}\`);
            }
          }
        }
      }

      // 5. Physical Shelf checks
      if (scenario.view === "shelf") {
        const spines = Array.from(document.querySelectorAll('.shelf-spine-card'));
        if (spines.length === 0) {
          failures.push("Physical Shelf expected spine cards but found none");
        } else if (scenario.width >= 1024) {
          const sr = spines[0].getBoundingClientRect();
          if (sr.height < 300) {
            failures.push(\`Shelf spine too small at desktop width: \${sr.height.toFixed(1)}px\`);
          }
          const tinyText = Array.from(spines[0].querySelectorAll('p, span')).filter((el) => {
            const fsPx = parseFloat(getComputedStyle(el).fontSize);
            return el.textContent?.trim() && fsPx < 9;
          });
          if (tinyText.length > 0) {
            failures.push(\`Shelf spine has sub-9px text: "\${tinyText[0].textContent?.trim()}"\`);
          }
        }
      }
      if (scenario.view === "shelf-empty") {
        if (!document.querySelector('[data-testid="shelf-empty-state"]')) {
          failures.push("Empty Physical Shelf state container not rendered");
        }
      }

      // 6. Media View checks
      if (scenario.view === "media") {
        const label = document.querySelector('[data-testid="media-inspect-label"]');
        const input = label?.closest('label')?.querySelector('input');
        if (label && input) {
          const gap = input.getBoundingClientRect().top - label.getBoundingClientRect().bottom;
          if (gap < 6) {
            failures.push(\`Media inspect label too close to input border: \${gap.toFixed(1)}px\`);
          }
        }
        if (!document.querySelector('[data-testid="media-guidance-panel"]')) {
          failures.push("Media guidance/summary panel not rendered below devices");
        }
      }

      // 7. Console Mode checks
      if (scenario.mode === "console" && scenario.view === "console-slider") {
        const deck = document.querySelector('[data-cs-part="console-deck"]');
        if (deck) {
          const nav = deck.querySelector('nav');
          const rightCluster = deck.lastElementChild;
          if (nav && rightCluster && nav !== rightCluster) {
            const nr = nav.getBoundingClientRect();
            const rr = rightCluster.getBoundingClientRect();
            const sameRow = Math.abs(nr.top - rr.top) < 20;
            if (sameRow && nr.right > rr.left + 1) {
              failures.push(\`ConsoleTopDeck nav overlaps right cluster: navRight=\${nr.right.toFixed(1)} > rightLeft=\${rr.left.toFixed(1)}\`);
            }
          }
        }
        const footer = document.querySelector('footer');
        const main = document.querySelector('main');
        if (scenario.width >= 1280 && scenario.height >= 900) {
          if (document.documentElement.scrollHeight > window.innerHeight + 2) {
            failures.push(\`Console Mode page overflows viewport vertically: \${document.documentElement.scrollHeight} > \${window.innerHeight}\`);
          }
          if (main && main.scrollHeight > main.clientHeight + 2) {
            failures.push(\`Console Mode main region scrolls at 1440x900: \${main.scrollHeight} > \${main.clientHeight}\`);
          }
        }
        if (footer) {
          const fr = footer.getBoundingClientRect();
          const ctas = Array.from(document.querySelectorAll('main section button'));
          for (const btn of ctas) {
            const br = btn.getBoundingClientRect();
            if (br.width > 0 && br.bottom > fr.top + 1) {
              failures.push(\`Console CTA "\${btn.textContent?.trim()}" overlapped by bottom HUD (btnBottom=\${br.bottom.toFixed(1)} > hudTop=\${fr.top.toFixed(1)})\`);
            }
          }
        }
        const tiles = Array.from(document.querySelectorAll('[data-console-card-key]'));
        if (tiles.length >= 2) {
          const widths = tiles.map((el) => el.getBoundingClientRect().width);
          const bottoms = tiles.map((el) => {
            const base = el.querySelector('button')?.getBoundingClientRect();
            return base ? base.bottom : el.getBoundingClientRect().bottom;
          });
          if (Math.max(...widths) - Math.min(...widths) > 2) {
            failures.push(\`Console slider cards have inconsistent widths: \${widths.map((w) => w.toFixed(1)).join(", ")}\`);
          }
          if (Math.max(...bottoms) - Math.min(...bottoms) > 6) {
            failures.push(\`Console slider cards are misaligned vertically: \${bottoms.map((b) => b.toFixed(1)).join(", ")}\`);
          }
          // Single-title check
          for (const tile of tiles) {
            const title = tile.querySelector('h3')?.textContent?.trim();
            if (!title) continue;
            const imgArea = tile.querySelector('button > div:first-child');
            if (imgArea && imgArea.textContent?.includes(title)) {
              failures.push(\`Console slider card duplicates title "\${title}" inside image box\`);
            }
          }
        }
      }

      if (scenario.mode === "console" && scenario.view === "console-grid") {
        const tiles = Array.from(document.querySelectorAll('[data-console-card-key]'));
        for (const tile of tiles) {
          const title = tile.querySelector('h3')?.textContent?.trim();
          const imgArea = tile.querySelector('button > div:first-child');
          if (title && imgArea && imgArea.textContent?.includes(title)) {
            failures.push(\`Console grid card duplicates title "\${title}" inside image box\`);
          }
        }
      }

      return { failures, warnings };
    })()`,
  });

  if (result.exceptionDetails) {
    throw new Error(`CDP evaluation failed: ${result.exceptionDetails.text}`);
  }
  return result.result.value;
}

function buildScenarios() {
  const list = [];
  const desktopTabs = [
    { view: "library", query: "tab=library" },
    { view: "shelf", query: "tab=shelf" },
    { view: "shelf-empty", query: "tab=shelf&empty=shelf" },
    { view: "media", query: "tab=media" },
    { view: "print", query: "tab=print" },
    { view: "settings", query: "tab=settings" },
  ];
  const sizes = [
    { width: 1440, height: 900 },
    { width: 1024, height: 768 },
    { width: 800, height: 900 },
    { width: 390, height: 844 },
  ];

  // Full Desktop + Console matrix in EN and TR
  for (const lang of ["en", "tr"]) {
    for (const sz of sizes) {
      for (const tab of desktopTabs) {
        // Limit shelf-empty to 1440 & 800 to stay fast while covering responsive
        if (tab.view === "shelf-empty" && sz.width !== 1440 && sz.width !== 800) continue;
        list.push({
          lang,
          mode: "desktop",
          view: tab.view,
          width: sz.width,
          height: sz.height,
          url: `?qa=1&lang=${lang}&uiMode=desktop&${tab.query}`,
        });
      }
    }
    for (const sz of [
      { width: 1440, height: 900 },
      { width: 1024, height: 768 },
    ]) {
      list.push({
        lang,
        mode: "console",
        view: "console-slider",
        width: sz.width,
        height: sz.height,
        url: `?qa=1&lang=${lang}&uiMode=console&consoleView=slider`,
      });
      list.push({
        lang,
        mode: "console",
        view: "console-grid",
        width: sz.width,
        height: sz.height,
        url: `?qa=1&lang=${lang}&uiMode=console&consoleView=grid`,
      });
    }
  }

  // Long-text DE spot-check across key responsive surfaces
  for (const item of [
    { mode: "desktop", view: "library", width: 800, height: 900, query: "uiMode=desktop&tab=library" },
    { mode: "desktop", view: "print", width: 1440, height: 900, query: "uiMode=desktop&tab=print" },
    { mode: "desktop", view: "shelf", width: 1440, height: 900, query: "uiMode=desktop&tab=shelf" },
    { mode: "desktop", view: "media", width: 1024, height: 768, query: "uiMode=desktop&tab=media" },
    { mode: "console", view: "console-slider", width: 1440, height: 900, query: "uiMode=console&consoleView=slider" },
  ]) {
    list.push({
      lang: "de",
      ...item,
      url: `?qa=1&lang=de&${item.query}`,
    });
  }

  return list;
}

async function main() {
  const browserPath = findBrowserExecutable();
  if (!browserPath) {
    console.error("Visual QA failed: No Chromium/Edge/Chrome executable found. Set CHROME_PATH.");
    process.exit(1);
  }

  fs.mkdirSync(outDir, { recursive: true });
  const vitePort = await getFreePort();
  const cdpPort = await getFreePort();
  const baseUrl = `http://127.0.0.1:${vitePort}`;

  const viteBin = path.join(root, "node_modules", "vite", "bin", "vite.js");
  const viteProc = spawn(
    process.execPath,
    [viteBin, "--host", "127.0.0.1", "--port", String(vitePort), "--strictPort"],
    { cwd: root, stdio: "ignore" },
  );

  const userDataDir = path.join(outDir, ".browser-profile");
  fs.mkdirSync(userDataDir, { recursive: true });
  const browserProc = spawn(
    browserPath,
    [
      "--headless=new",
      "--disable-gpu",
      "--no-sandbox",
      "--disable-dev-shm-usage",
      "--hide-scrollbars",
      `--user-data-dir=${userDataDir}`,
      `--remote-debugging-port=${cdpPort}`,
      "about:blank",
    ],
    { stdio: "ignore" },
  );

  let cdp = null;
  try {
    await waitForHttp(baseUrl, 30_000);
    await waitForHttp(`http://127.0.0.1:${cdpPort}/json/version`, 20_000);

    const targetsRes = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
    const targets = await targetsRes.json();
    const pageTarget = targets.find((t) => t.type === "page") || targets[0];
    if (!pageTarget?.webSocketDebuggerUrl) {
      throw new Error("Could not find CDP page target");
    }

    cdp = new CdpClient(pageTarget.webSocketDebuggerUrl);
    await cdp.connect();
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");

    const scenarios = buildScenarios();
    const allFailures = [];
    let currentLang = null;
    let activeTargetId = pageTarget.id;

    for (const sc of scenarios) {
      if (currentLang !== null && currentLang !== sc.lang) {
        const oldTargetId = activeTargetId;
        const { targetId } = await cdp.send("Target.createTarget", { url: "about:blank" });
        const targets2 = await (await fetch(`http://127.0.0.1:${cdpPort}/json/list`)).json();
        const nextTarget = targets2.find((t) => t.id === targetId);
        if (nextTarget?.webSocketDebuggerUrl) {
          cdp.close();
          cdp = new CdpClient(nextTarget.webSocketDebuggerUrl);
          await cdp.connect();
          await cdp.send("Page.enable");
          await cdp.send("Runtime.enable");
          activeTargetId = targetId;
          if (oldTargetId) {
            await cdp.send("Target.closeTarget", { targetId: oldTargetId }).catch(() => {});
          }
        }
      }
      currentLang = sc.lang;

      await cdp.send("Emulation.setDeviceMetricsOverride", {
        width: sc.width,
        height: sc.height,
        deviceScaleFactor: 1,
        mobile: sc.width < 640,
      });

      const targetUrl = `${baseUrl}/${sc.url}`;
      await cdp.send("Page.navigate", { url: targetUrl });
      await new Promise((r) => setTimeout(r, 700));

      // Wait deterministically for the target view's landmark element
      const expectedSelector =
        sc.view === "shelf"
          ? ".shelf-spine-card"
          : sc.view === "shelf-empty"
            ? '[data-testid="shelf-empty-state"]'
            : sc.view === "media"
              ? '[data-testid="media-guidance-panel"]'
              : sc.view === "print"
                ? 'svg[aria-label] rect[data-image-slot="cover"]'
                : sc.mode === "console"
                  ? "[data-console-card-key]"
                  : '[data-cs-part="library-grid"]';
      let ready = false;
      const waitStart = Date.now();
      while (!ready && Date.now() - waitStart < 6000) {
        const probe = await cdp.send("Runtime.evaluate", {
          returnByValue: true,
          expression: `Boolean(document.querySelector(${JSON.stringify(expectedSelector)}))`,
        });
        ready = Boolean(probe?.result?.value);
        if (!ready) await new Promise((r) => setTimeout(r, 150));
      }
      await new Promise((r) => setTimeout(r, 250));

      const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
      const fileName = `${sc.lang}-${sc.width}x${sc.height}-${sc.view}.png`;
      fs.writeFileSync(path.join(outDir, fileName), Buffer.from(shot.data, "base64"));

      const { failures } = await runChecks(cdp, sc);
      if (failures.length > 0) {
        allFailures.push({ fileName, failures });
        console.error(`[FAIL] ${fileName}`);
        for (const f of failures) console.error(`       - ${f}`);
      } else {
        console.log(`[PASS] ${fileName}`);
      }
    }

    console.log(`\nVisual QA complete: ${scenarios.length - allFailures.length}/${scenarios.length} passed.`);
    console.log(`Screenshots saved to: ${outDir}`);
    if (allFailures.length > 0) {
      process.exitCode = 1;
    }
  } finally {
    cdp?.close();
    try {
      browserProc.kill("SIGTERM");
    } catch {
      // ignore
    }
    try {
      viteProc.kill("SIGTERM");
    } catch {
      // ignore
    }
    try {
      fs.rmSync(userDataDir, { recursive: true, force: true });
    } catch {
      // ignore
    }
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
