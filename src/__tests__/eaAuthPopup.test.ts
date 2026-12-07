import { beforeEach, describe, expect, it, vi } from "vitest";
import eaPopupScript from "../../src-tauri/src/auth_webview/ea_popup_init.js?raw";

const callbackNonce = "test-operation-nonce";

function startEaPage(hostname = "signin.ea.com") {
  const location = { hostname, href: "" };
  let check = () => {};
  const page = {
    location,
    addEventListener: (_event: string, callback: () => void) => {
      check = callback;
    },
  };
  const script = eaPopupScript.replaceAll("__COLD_SHELF_CALLBACK_NONCE__", callbackNonce);
  new Function("window", "document", "setInterval", script)(page, document, vi.fn());
  return { location, check: () => check() };
}

describe("EA social login popup cleanup", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    document.body.innerText = "";
  });

  it("requests popup cleanup when EA asks to send a verification code", () => {
    const page = startEaPage();
    document.body.innerText = "Verify your identity\nSend code";
    page.check();
    expect(page.location.href).toBe(`https://coldshelf.internal/close-social-popups?nonce=${callbackNonce}`);

    page.location.href = "";
    page.check();
    expect(page.location.href).toBe("");
  });

  it("recognizes visible code fields without closing the active provider login", () => {
    const page = startEaPage();
    document.body.innerHTML = '<input autocomplete="one-time-code">';
    page.check();
    expect(page.location.href).toBe("");

    const input = document.querySelector("input")!;
    Object.defineProperty(input, "getClientRects", { value: () => [new DOMRect()] });
    const provider = startEaPage("accounts.google.com");
    provider.check();
    expect(provider.location.href).toBe("");
    page.check();
    expect(page.location.href).toBe(`https://coldshelf.internal/close-social-popups?nonce=${callbackNonce}`);
  });

  it("does not close a social login on an ordinary EA sign-in page", () => {
    const page = startEaPage();
    document.body.innerHTML = "<h1>Sign in</h1><button>Google</button>";
    page.check();
    expect(page.location.href).toBe("");
  });
});
