import { beforeEach, describe, expect, it, vi } from "vitest";
import ubisoftPopupScript from "../../src-tauri/src/auth_webview/ubisoft_popup_init.js?raw";
import oauthStoresSource from "../../src-tauri/src/auth_webview/oauth_stores.rs?raw";

const callbackNonce = "test-operation-nonce";
const ubisoftAuthScript = oauthStoresSource.match(
  /fn ubisoft_init_script\(\) -> &'static str \{\s*r#"(.*?)"#\s*\}/s,
)?.[1];

function startPage(hostname = "connect.ubisoft.com", pathname = "/login") {
  const location = { hostname, pathname, href: "" };
  let check = () => {};
  const page = {
    location,
    addEventListener: (_event: string, callback: () => void) => {
      check = callback;
    },
  };
  const script = ubisoftPopupScript.replaceAll("__COLD_SHELF_CALLBACK_NONCE__", callbackNonce);
  new Function("window", "document", "setInterval", script)(page, document, vi.fn());
  return { location, check: () => check() };
}

function addInput(attributes: Record<string, string>, visible = true) {
  const input = document.createElement("input");
  for (const [key, value] of Object.entries(attributes)) input.setAttribute(key, value);
  if (visible) Object.defineProperty(input, "getClientRects", { value: () => [new DOMRect()] });
  document.body.append(input);
}

describe("Ubisoft social login popup cleanup", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
  });

  it("requests popup cleanup once per visible verification screen", () => {
    const page = startPage();
    addInput({ autocomplete: "one-time-code" }, false);
    page.check();
    expect(page.location.href).toBe("");

    addInput({ autocomplete: "one-time-code" });
    page.check();
    expect(page.location.href).toBe(`https://coldshelf.internal/close-social-popups?nonce=${callbackNonce}`);
    page.location.href = "";
    page.check();
    expect(page.location.href).toBe("");

    document.body.innerHTML = "";
    page.check();
    for (let i = 0; i < 6; i++) addInput({ maxlength: "1" });
    page.check();
    expect(page.location.href).toBe(`https://coldshelf.internal/close-social-popups?nonce=${callbackNonce}`);
  });

  it("does not interrupt a normal sign-in or a different page", () => {
    const page = startPage();
    addInput({ type: "email" });
    addInput({ type: "password" });
    page.check();
    expect(page.location.href).toBe("");

    addInput({ autocomplete: "one-time-code" });
    const provider = startPage("www.facebook.com");
    provider.check();
    expect(provider.location.href).toBe("");
    const otherPage = startPage("connect.ubisoft.com", "/ready");
    otherPage.check();
    expect(otherPage.location.href).toBe("");
  });

  it("extracts the saved session only when the completion redirect is intercepted", () => {
    expect(ubisoftAuthScript).toBeDefined();
    const data = JSON.stringify({
      ticket: "new-ticket",
      sessionId: "new-session",
      userId: "user-1",
      expirationDate: Date.now() + 60_000,
    });
    const location = { hostname: "connect.ubisoft.com", pathname: "/login", href: "" };
    const page = {
      location,
      localStorage: { getItem: (key: string) => key === "PRODloginData" ? data : null },
      __coldShelfUbisoftComplete: () => {},
    };
    new Function("window", ubisoftAuthScript!.replaceAll("__COLD_SHELF_CALLBACK_NONCE__", callbackNonce))(page);
    expect(location.href).toBe("");
    page.__coldShelfUbisoftComplete();
    expect(location.href).toBe(
      `https://coldshelf.internal/auth-callback?store=ubisoft&nonce=${callbackNonce}&token=new-ticket&session_id=new-session&user_id=user-1`,
    );
    location.href = "";
    page.__coldShelfUbisoftComplete();
    expect(location.href).toBe("");
  });

  it.each([
    null,
    "invalid-json",
    JSON.stringify({ ticket: "expired", expirationDate: Date.now() - 60_000 }),
    JSON.stringify({ twoFactorAuthenticationTicket: "pending" }),
  ])("reports an error instead of linking when the saved session is invalid", (data) => {
    expect(ubisoftAuthScript).toBeDefined();
    const location = { hostname: "connect.ubisoft.com", pathname: "/login", href: "" };
    const page = {
      location,
      localStorage: { getItem: () => data },
      __coldShelfUbisoftComplete: () => {},
    };
    new Function("window", ubisoftAuthScript!.replaceAll("__COLD_SHELF_CALLBACK_NONCE__", callbackNonce))(page);
    page.__coldShelfUbisoftComplete();
    const callback = new URL(location.href);
    expect(callback.searchParams.get("nonce")).toBe(callbackNonce);
    expect(callback.searchParams.has("token")).toBe(false);
    expect(callback.searchParams.get("error")).toContain("no valid session ticket");
  });
});
