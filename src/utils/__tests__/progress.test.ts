import { describe, expect, it } from "vitest";
import type { JobInfo } from "../../types/models";
import { jobDetail, jobTitle, replaceLeading } from "../progress";

function makeJob(overrides: Partial<JobInfo>): JobInfo {
  return {
    id: "j1",
    title: "Merging",
    detail: "4 PDFs",
    symbol: "files",
    progress: 0.5,
    status: { kind: "running" },
    outputs: [],
    ...overrides,
  };
}

describe("replaceLeading", () => {
  it("replaces only a matching leading prefix", () => {
    expect(replaceLeading("Converting to WEBP", [["Converting to", "Converted to"]])).toBe(
      "Converted to WEBP",
    );
    expect(replaceLeading("Custom job", [["Converting to", "Converted to"]])).toBe("Custom job");
  });
});

describe("jobTitle", () => {
  it("maps done and failed states to clear past-tense and error titles", () => {
    expect(jobTitle(makeJob({ title: "Merging", status: { kind: "done" } }))).toBe("Merged");
    expect(jobTitle(makeJob({ title: "Compressing", status: { kind: "done" } }))).toBe("Compressed");
    expect(jobTitle(makeJob({ title: "Converting to PNG", status: { kind: "done" } }))).toBe(
      "Converted to PNG",
    );
    expect(jobTitle(makeJob({ title: "Changing speed", status: { kind: "done" } }))).toBe(
      "Changed speed",
    );
    expect(
      jobTitle(
        makeJob({
          title: "Compressing",
          status: { kind: "failed", message: "Disk full" },
        }),
      ),
    ).toBe("Couldn’t compress");
    expect(jobTitle(makeJob({ status: { kind: "cancelled" } }))).toBe("Cancelled");
    expect(jobTitle(makeJob({ title: "Merging", status: { kind: "running" } }))).toBe("Merging");
  });
});

describe("jobDetail", () => {
  it("formats detail strings per status", () => {
    expect(jobDetail(makeJob({ status: { kind: "running" } }))).toBe("4 PDFs");
    expect(jobDetail(makeJob({ status: { kind: "waiting" } }))).toBe("Waiting · 4 PDFs");
    expect(jobDetail(makeJob({ status: { kind: "cancelled" } }))).toBe("Cancelled · 4 PDFs");
    expect(jobDetail(makeJob({ status: { kind: "failed", message: "Bad PDF" } }))).toBe("Bad PDF");
    expect(jobDetail(makeJob({ status: { kind: "done" } }))).toBe("4 PDFs");
  });
});
