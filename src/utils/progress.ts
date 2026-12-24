import type { JobInfo } from "../types/models";

export const DONE_TITLE_MAP: [string, string][] = [
  ["Converting to", "Converted to"],
  ["Merging", "Merged"],
  ["Splitting", "Split"],
  ["Organizing", "Organized"],
  ["Compressing", "Compressed"],
  ["Trimming", "Trimmed"],
  ["Cropping", "Cropped"],
  ["Resizing", "Resized"],
  ["Rotating", "Rotated"],
  ["Joining", "Joined"],
  ["Normalizing", "Normalized"],
  ["Redacting", "Redacted"],
  ["Creating", "Created"],
  ["Framing", "Framed"],
  ["Editing", "Edited"],
  ["Bleeping", "Bleeped"],
  ["Extracting", "Extracted"],
  ["Zipping", "Zipped"],
  ["Muting", "Muted"],
  ["Fading", "Faded"],
  ["Shifting", "Shifted"],
  ["Changing speed", "Changed speed"],
  ["Saving frames", "Saved frames"],
];

export const FAIL_TITLE_MAP: [string, string][] = [
  ["Converting to", "Couldn’t convert to"],
  ["Merging", "Couldn’t merge"],
  ["Splitting", "Couldn’t split"],
  ["Organizing", "Couldn’t organize"],
  ["Compressing", "Couldn’t compress"],
  ["Trimming", "Couldn’t trim"],
  ["Cropping", "Couldn’t crop"],
  ["Resizing", "Couldn’t resize"],
  ["Rotating", "Couldn’t rotate"],
  ["Joining", "Couldn’t join"],
  ["Normalizing", "Couldn’t normalize"],
  ["Redacting", "Couldn’t redact"],
  ["Creating", "Couldn’t create"],
  ["Framing", "Couldn’t frame"],
  ["Editing", "Couldn’t edit"],
  ["Bleeping", "Couldn’t bleep"],
  ["Extracting", "Couldn’t extract"],
  ["Zipping", "Couldn’t zip"],
  ["Muting", "Couldn’t mute"],
  ["Fading", "Couldn’t fade"],
  ["Shifting", "Couldn’t shift"],
  ["Changing speed", "Couldn’t change speed"],
  ["Saving frames", "Couldn’t save frames"],
];

export function replaceLeading(title: string, pairs: [string, string][]): string {
  for (const [from, to] of pairs) {
    if (title.startsWith(from)) {
      return to + title.slice(from.length);
    }
  }
  return title;
}

export function jobTitle(job: JobInfo): string {
  switch (job.status.kind) {
    case "failed":
      return replaceLeading(job.title, FAIL_TITLE_MAP);
    case "done":
      return replaceLeading(job.title, DONE_TITLE_MAP);
    case "cancelled":
      return "Cancelled";
    default:
      return job.title;
  }
}

export function jobDetail(job: JobInfo): string {
  switch (job.status.kind) {
    case "failed":
      return job.status.message;
    case "done":
      return job.detail;
    case "cancelled":
      return `Cancelled · ${job.detail}`;
    case "waiting":
      return `Waiting · ${job.detail}`;
    case "running":
      return job.detail;
  }
}
