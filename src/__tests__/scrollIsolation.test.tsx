import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { useScrollLock } from "../hooks/useScrollLock";

function ScrollLockProbe({ locked }: { locked: boolean }) {
  useScrollLock(locked);
  return null;
}

describe("useScrollLock", () => {
  afterEach(() => {
    cleanup();
    document.documentElement.style.overflow = "";
    document.body.style.overflow = "";
  });

  it("locks html and body overflow while active and restores original styles on unmount", () => {
    document.documentElement.style.overflow = "auto";
    document.body.style.overflow = "visible";

    const { unmount } = render(<ScrollLockProbe locked={true} />);
    expect(document.documentElement.style.overflow).toBe("hidden");
    expect(document.body.style.overflow).toBe("hidden");

    unmount();
    expect(document.documentElement.style.overflow).toBe("auto");
    expect(document.body.style.overflow).toBe("visible");
  });

  it("preserves scroll lock across nested overlays until the final lock releases", () => {
    const outer = render(<ScrollLockProbe locked={true} />);
    const inner = render(<ScrollLockProbe locked={true} />);

    expect(document.documentElement.style.overflow).toBe("hidden");
    expect(document.body.style.overflow).toBe("hidden");

    inner.unmount();
    expect(document.documentElement.style.overflow).toBe("hidden");
    expect(document.body.style.overflow).toBe("hidden");

    outer.unmount();
    expect(document.documentElement.style.overflow).toBe("");
    expect(document.body.style.overflow).toBe("");
  });
});
