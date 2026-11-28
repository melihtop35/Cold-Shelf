import { beforeEach, describe, expect, it, vi } from "vitest";
import epicInitScript from "../../src-tauri/src/auth_webview/epic_init.js?raw";

function startEpicPage(hostname = "www.epicgames.com", pathname = "/id/login", protocol = "https:", port = "") {
  const location = { hostname, pathname, protocol, port, href: "" };
  let check = () => {};
  const page = {
    location,
    addEventListener: (_event: string, callback: () => void) => {
      check = callback;
    },
  };
  const interval = vi.fn();
  const script = epicInitScript.replaceAll("__COLD_SHELF_CALLBACK_NONCE__", "test-nonce");
  new Function("window", "document", "setInterval", script)(page, document, interval);
  return { location, check: () => check() };
}

function addInput(attributes: Record<string, string>, visible = true) {
  const input = document.createElement("input");
  for (const [key, value] of Object.entries(attributes)) input.setAttribute(key, value);
  if (visible) Object.defineProperty(input, "getClientRects", { value: () => [new DOMRect()] });
  document.body.append(input);
}

describe("Epic social login popup cleanup", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
  });

  it("requests popup cleanup when the six-digit verification screen appears", () => {
    const page = startEpicPage();
    addInput({ type: "email" });
    page.check();
    expect(page.location.href).toBe("");

    document.body.innerHTML = "";
    for (let i = 0; i < 6; i++) addInput({ maxlength: "1" });
    page.check();
    expect(page.location.href).toBe("https://coldshelf.internal/close-social-popups?nonce=test-nonce");

    page.location.href = "";
    page.check();
    expect(page.location.href).toBe("");

    document.body.innerHTML = "";
    page.check();
    addInput({ autocomplete: "one-time-code" });
    page.check();
    expect(page.location.href).toBe("https://coldshelf.internal/close-social-popups?nonce=test-nonce");
  });

  it("recognizes an accessible one-time-code field but ignores hidden fields and other hosts", () => {
    const page = startEpicPage();
    addInput({ autocomplete: "one-time-code" }, false);
    for (let i = 0; i < 6; i++) addInput({ maxlength: "1" }, false);
    page.check();
    expect(page.location.href).toBe("");

    addInput({ autocomplete: "one-time-code" });
    page.check();
    expect(page.location.href).toBe("https://coldshelf.internal/close-social-popups?nonce=test-nonce");
    const other = startEpicPage("accounts.google.com");
    other.check();
    expect(other.location.href).toBe("");
  });

  it("keeps extracting Epic authorization codes after verification", () => {
    const page = startEpicPage("www.epicgames.com", "/id/api/redirect");
    document.body.textContent = JSON.stringify({ authorizationCode: "example-code" });
    page.check();
    expect(page.location.href).toBe(
      "https://coldshelf.internal/auth-callback?store=epic&nonce=test-nonce&code=example-code",
    );
  });

  it("does not extract codes from insecure or lookalike redirects", () => {
    document.body.textContent = JSON.stringify({ authorizationCode: "example-code" });
    for (const page of [
      startEpicPage("www.epicgames.com", "/id/api/redirect", "http:"),
      startEpicPage("www.epicgames.com", "/id/api/redirect", "https:", "444"),
      startEpicPage("www.epicgames.com", "/id/api/redirect/other"),
      startEpicPage("www.epicgames.com.evil.example", "/id/api/redirect"),
    ]) {
      page.check();
      expect(page.location.href).toBe("");
    }
  });
});
