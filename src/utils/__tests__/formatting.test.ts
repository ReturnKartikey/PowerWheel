import { describe, expect, it } from "vitest";
import {
  estimateCompressedSize,
  formatBytes,
  formatSizeDelta,
  formatTimecode,
} from "../formatting";

describe("formatBytes", () => {
  it("handles zero, negative, and non-finite inputs", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(-42)).toBe("0 B");
    expect(formatBytes(Number.NaN)).toBe("0 B");
    expect(formatBytes(Number.POSITIVE_INFINITY)).toBe("0 B");
  });

  it("formats bytes, KB, MB, and GB cleanly", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(5.5 * 1024 * 1024)).toBe("5.5 MB");
    expect(formatBytes(120 * 1024 * 1024)).toBe("120 MB");
    expect(formatBytes(2 * 1024 * 1024 * 1024)).toBe("2.0 GB");
  });
});

describe("formatTimecode", () => {
  it("formats sub-hour and multi-hour timestamps", () => {
    expect(formatTimecode(0)).toBe("0:00.0");
    expect(formatTimecode(65.4)).toBe("1:05.4");
    expect(formatTimecode(65.4, false)).toBe("1:05");
    expect(formatTimecode(3661.2)).toBe("1:01:01.2");
    expect(formatTimecode(-5)).toBe("0:00.0");
  });
});

describe("formatSizeDelta", () => {
  it("returns null when input or output sizes are missing", () => {
    expect(formatSizeDelta(null, 100)).toBeNull();
    expect(formatSizeDelta(100, undefined)).toBeNull();
    expect(formatSizeDelta(0, 100)).toBeNull();
  });

  it("shows savings for smaller outputs and +pct for larger outputs", () => {
    const smaller = formatSizeDelta(5.5 * 1024 * 1024, 3.8 * 1024 * 1024);
    expect(smaller).not.toBeNull();
    expect(smaller?.saved).toBe(true);
    expect(smaller?.percent).toBe(-31);
    expect(smaller?.label).toBe("5.5 MB → 3.8 MB (-31%)");

    const larger = formatSizeDelta(1000, 1250);
    expect(larger?.saved).toBe(false);
    expect(larger?.percent).toBe(25);
    expect(larger?.label).toContain("+25%");
  });
});

describe("estimateCompressedSize", () => {
  it("returns null for empty inputs", () => {
    expect(estimateCompressedSize(0, "balanced", 0, null, true)).toBeNull();
  });

  it("estimates tighter ranges for strong preset and smaller target cap", () => {
    const balanced = estimateCompressedSize(10 * 1024 * 1024, "balanced", 0, null, true);
    const strong = estimateCompressedSize(10 * 1024 * 1024, "strong", 1280, null, true);
    expect(balanced).not.toBeNull();
    expect(strong).not.toBeNull();
    expect(strong!.highBytes).toBeLessThan(balanced!.highBytes);

    const capped = estimateCompressedSize(10 * 1024 * 1024, "balanced", 0, 2 * 1024 * 1024, true);
    expect(capped?.highBytes).toBe(2 * 1024 * 1024);
    expect(capped?.label).toContain("Target ≤ 2.0 MB");
  });
});
