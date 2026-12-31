import { describe, expect, it, beforeEach } from "vitest";
import { applyCustomAccentHex, clearAccentOverrides } from "../accent";

function makeStyleMock() {
  const map = new Map<string, string>();
  return {
    setProperty: (k: string, v: string) => map.set(k, v),
    removeProperty: (k: string) => map.delete(k),
    getPropertyValue: (k: string) => map.get(k) ?? "",
  };
}

describe("accent helpers", () => {
  beforeEach(() => {
    const style = makeStyleMock();
    (globalThis as unknown as { document: unknown }).document = {
      documentElement: { style },
    };
    (globalThis as unknown as { window: unknown }).window = {
      matchMedia: () => ({ matches: true }),
    };
  });

  it("applies custom CSS variables for valid dark accent hex", () => {
    applyCustomAccentHex("#ec6a2c", "dark");
    const style = document.documentElement.style;
    expect(style.getPropertyValue("--ot-accent")).toBe("#ec6a2c");
    expect(style.getPropertyValue("--ot-on-accent")).toBe("#ffffff");
    expect(style.getPropertyValue("--ot-accent-glow")).toContain("236, 106, 44");
  });

  it("switches on-accent foreground to dark ink for bright accents", () => {
    applyCustomAccentHex("#f5e663", "light");
    expect(document.documentElement.style.getPropertyValue("--ot-on-accent")).toBe("#181715");
  });

  it("clears overrides when given an invalid hex string", () => {
    applyCustomAccentHex("#ec6a2c", "dark");
    applyCustomAccentHex("not-a-color", "dark");
    expect(document.documentElement.style.getPropertyValue("--ot-accent")).toBe("");
    clearAccentOverrides();
    expect(document.documentElement.style.getPropertyValue("--ot-accent-hover")).toBe("");
  });
});
