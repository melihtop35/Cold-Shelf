import { describe, expect, it } from "vitest";
import { scaleFontSizeValue } from "../theme/textScalePostcss";

describe("text scale PostCSS plugin", () => {
  it("scales absolute and Tailwind font sizes with a neutral fallback", () => {
    expect(scaleFontSizeValue("11px")).toBe("calc(11px * var(--cs-text-scale, 1))");
    expect(scaleFontSizeValue("0.875rem")).toBe("calc(0.875rem * var(--cs-text-scale, 1))");
    expect(scaleFontSizeValue("var(--text-sm)")).toBe("calc(var(--text-sm) * var(--cs-text-scale, 1))");
    expect(scaleFontSizeValue("clamp(1rem, 2vw, 2rem)")).toBe(
      "calc(clamp(1rem, 2vw, 2rem) * var(--cs-text-scale, 1))",
    );
  });

  it("leaves relative, keyword and already-scaled sizes alone so scaling never compounds", () => {
    for (const value of ["inherit", "1em", "0.8em", "80%", "93.75%", "smaller", "var(--other)", "0"]) {
      expect(scaleFontSizeValue(value)).toBeNull();
    }
    expect(scaleFontSizeValue("calc(11px * var(--cs-text-scale, 1))")).toBeNull();
  });
});
