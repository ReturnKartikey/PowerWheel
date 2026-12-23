export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let val = bytes;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return `${val >= 100 || idx === 0 ? val.toFixed(0) : val.toFixed(1)} ${units[idx]}`;
}

export function formatTimecode(seconds: number, tenths = true): string {
  const clamped = Math.max(0, Number.isFinite(seconds) ? seconds : 0);
  const hrs = Math.floor(clamped / 3600);
  const mins = Math.floor((clamped % 3600) / 60);
  const secs = clamped % 60;
  const secStr = tenths
    ? secs.toFixed(1).padStart(4, "0")
    : Math.floor(secs).toString().padStart(2, "0");
  if (hrs > 0) {
    return `${hrs}:${mins.toString().padStart(2, "0")}:${secStr}`;
  }
  return `${mins}:${secStr}`;
}

export interface SizeDeltaInfo {
  label: string;
  saved: boolean;
  percent: number;
}

/**
 * Formats a compact before/after size comparison pill (e.g. `5.5 MB → 3.8 MB (-31%)`).
 * Returns `null` when either size is missing or zero.
 */
export function formatSizeDelta(
  inputBytes?: number | null,
  outputBytes?: number | null,
): SizeDeltaInfo | null {
  if (
    typeof inputBytes !== "number" ||
    typeof outputBytes !== "number" ||
    !Number.isFinite(inputBytes) ||
    !Number.isFinite(outputBytes) ||
    inputBytes <= 0 ||
    outputBytes <= 0
  ) {
    return null;
  }
  const diffPct = Math.round(((outputBytes - inputBytes) / inputBytes) * 100);
  const sign = diffPct > 0 ? "+" : "";
  return {
    label: `${formatBytes(inputBytes)} → ${formatBytes(outputBytes)} (${sign}${diffPct}%)`,
    saved: outputBytes < inputBytes,
    percent: diffPct,
  };
}

export interface CompressionEstimate {
  lowBytes: number;
  highBytes: number;
  label: string;
}

/**
 * Returns a rough estimated output size range for CompressTool preview UI.
 */
export function estimateCompressedSize(
  totalBytes: number,
  preset: "balanced" | "strong",
  resizeLongEdge: number,
  targetBytes: number | null,
  isPdf: boolean,
): CompressionEstimate | null {
  if (!Number.isFinite(totalBytes) || totalBytes <= 0) return null;

  let lowRatio = preset === "strong" ? (isPdf ? 0.28 : 0.25) : isPdf ? 0.45 : 0.40;
  let highRatio = preset === "strong" ? (isPdf ? 0.58 : 0.55) : isPdf ? 0.80 : 0.75;

  if (resizeLongEdge > 0 && resizeLongEdge <= 1280) {
    lowRatio *= 0.72;
    highRatio *= 0.75;
  } else if (resizeLongEdge > 0 && resizeLongEdge <= 1600) {
    lowRatio *= 0.85;
    highRatio *= 0.88;
  }

  let lowBytes = Math.max(1024, Math.round(totalBytes * lowRatio));
  let highBytes = Math.max(lowBytes, Math.round(totalBytes * highRatio));

  if (targetBytes !== null && targetBytes > 0) {
    const cap = Math.round(targetBytes);
    highBytes = Math.min(highBytes, cap);
    lowBytes = Math.min(lowBytes, cap);
    if (cap >= totalBytes) {
      return {
        lowBytes,
        highBytes: Math.min(totalBytes, highBytes),
        label: `≤ ${formatBytes(cap)} (est. ${formatBytes(lowBytes)}–${formatBytes(Math.min(totalBytes, highBytes))})`,
      };
    }
    return {
      lowBytes,
      highBytes: cap,
      label: `Target ≤ ${formatBytes(cap)}`,
    };
  }

  return {
    lowBytes,
    highBytes,
    label: `~${formatBytes(lowBytes)}–${formatBytes(highBytes)}`,
  };
}
