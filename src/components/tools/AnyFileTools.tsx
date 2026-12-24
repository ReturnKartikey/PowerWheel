import { invoke } from "@tauri-apps/api/core";
import { Search, ShieldAlert, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { fileBaseName } from "../../types/formats";
import type { AppSettings, CompressionPreset, MetadataField, ToolSessionPayload } from "../../types/models";
import { estimateCompressedSize } from "../../utils/formatting";
import {
  CheckboxControl,
  closeToolSession,
  formatBytes,
  FormRow,
  FormShell,
  NumberField,
  OrderedFileList,
  SidebarSection,
} from "./ToolShell";

interface InspectResp {
  entries: { path: string; name: string; size: number }[];
}

export function CompressTool({ session }: { session: ToolSessionPayload }) {
  const [preset, setPreset] = useState<CompressionPreset>("balanced");
  const [resizeLongEdge, setResizeLongEdge] = useState<number>(2048);
  const [useTargetSize, setUseTargetSize] = useState(false);
  const [targetMb, setTargetMb] = useState<number>(2);
  const [totalBytes, setTotalBytes] = useState<number>(0);
  const [pdfPages, setPdfPages] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);

  const isPdfSelection =
    session.files.length > 0 &&
    session.files.every((p) => p.toLowerCase().endsWith(".pdf"));

  useEffect(() => {
    invoke<AppSettings>("get_settings")
      .then((s) => {
        setPreset(s.compressionPreset);
        setResizeLongEdge(s.compressionResizeLongEdge);
      })
      .catch(() => {});
    invoke<InspectResp>("cmd_inspect_files", { paths: session.files })
      .then((res) => {
        setTotalBytes(res.entries.reduce((acc, e) => acc + (e.size || 0), 0));
      })
      .catch(() => {});
    if (isPdfSelection) {
      let cancelled = false;
      Promise.all(
        session.files.map((path) =>
          invoke<number>("cmd_get_pdf_page_count", { path }).catch(() => 0),
        ),
      ).then((counts) => {
        if (!cancelled) {
          const sum = counts.reduce((a, b) => a + b, 0);
          setPdfPages(sum > 0 ? sum : null);
        }
      });
      return () => {
        cancelled = true;
      };
    }
  }, [session.files, isPdfSelection]);

  const targetBytesVal =
    useTargetSize && targetMb > 0 ? Math.round(targetMb * 1024 * 1024) : null;
  const estimate = estimateCompressedSize(
    totalBytes,
    preset,
    resizeLongEdge,
    targetBytesVal,
    isPdfSelection,
  );

  const subtitle =
    session.files.length === 1
      ? `${fileBaseName(session.files[0])} · ${formatBytes(totalBytes)}${pdfPages ? ` · ${pdfPages} page${pdfPages === 1 ? "" : "s"}` : ""}`
      : `${session.files.length} files · ${formatBytes(totalBytes)} total${pdfPages ? ` · ${pdfPages} pages` : ""}`;

  const apply = async () => {
    setBusy(true);
    await invoke("cmd_run_compress", {
      files: session.files,
      preset,
      resizeLongEdge,
      targetBytes: targetBytesVal,
    });
    closeToolSession(session.sessionId);
  };

  const footerSummary = [
    pdfPages ? `${pdfPages} ${pdfPages === 1 ? "page" : "pages"}` : null,
    estimate ? `Est. ${estimate.label}` : null,
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <FormShell
      title="Compress"
      subtitle={subtitle}
      applyLabel="Compress"
      onApply={apply}
      onCancel={() => closeToolSession(session.sessionId)}
      busy={busy}
      footerLeft={
        footerSummary ? (
          <span className="ot-tabular">{footerSummary}</span>
        ) : undefined
      }
    >
      <div className="ot-card p-5 space-y-3">
        <div className="text-[12px] font-semibold uppercase tracking-wider text-[var(--ot-ink-muted)]">
          Preset
        </div>
        <div className="grid grid-cols-2 gap-3">
          {(
            [
              {
                id: "balanced",
                title: "Balanced",
              },
              {
                id: "strong",
                title: "Smallest",
              },
            ] as const
          ).map((item) => {
            const active = preset === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setPreset(item.id)}
                className={`ot-btn text-left px-4 py-3 rounded-xl border ${
                  active
                    ? "border-[var(--ot-accent)] bg-[var(--ot-accent-soft)]"
                    : "border-[var(--ot-card-border)] bg-[var(--ot-control)]"
                }`}
              >
                <div className="text-[14.5px] font-semibold">{item.title}</div>
              </button>
            );
          })}
        </div>
      </div>

      <div className="ot-card p-5 space-y-3">
        <FormRow
          label="Image max long edge"
          htmlFor="compress-long-edge"
          hint={resizeLongEdge === 0 ? "Original" : `${resizeLongEdge} px`}
        >
          <div className="flex flex-wrap gap-2 mb-2.5">
            {[
              { label: "Keep original", val: 0 },
              { label: "2048 px", val: 2048 },
              { label: "1600 px", val: 1600 },
              { label: "1280 px", val: 1280 },
            ].map((p) => (
              <button
                key={p.val}
                type="button"
                onClick={() => setResizeLongEdge(p.val)}
                className={`ot-btn px-3 py-1.5 rounded-md text-[13px] border ot-tabular ${
                  resizeLongEdge === p.val
                    ? "border-[var(--ot-accent)] bg-[var(--ot-accent-soft)] text-[var(--ot-accent)] font-medium"
                    : "border-[var(--ot-control-border)] bg-[var(--ot-control)]"
                }`}
              >
                {p.label}
              </button>
            ))}
          </div>
          <input
            id="compress-long-edge"
            type="number"
            min={0}
            max={16000}
            step={16}
            placeholder="Original"
            value={resizeLongEdge === 0 ? "" : resizeLongEdge}
            onChange={(e) => setResizeLongEdge(Math.max(0, Number(e.target.value) || 0))}
            className="ot-input ot-tabular w-full rounded-lg border border-[var(--ot-control-border)] bg-[var(--ot-control)] px-3.5 py-2 text-[14px]"
          />
        </FormRow>
      </div>

      <div className="ot-card p-5 space-y-3">
        <CheckboxControl
          id="compress-target-toggle"
          label="Target file size limit"
          checked={useTargetSize}
          onChange={setUseTargetSize}
        />
        {useTargetSize && (
          <NumberField
            id="compress-target-mb"
            label="Maximum size"
            value={targetMb}
            min={0.1}
            max={500}
            step={0.1}
            unit="MB"
            onChange={(v) => setTargetMb(Math.max(0.1, v))}
          />
        )}
      </div>
      {estimate && (
        <div className="ot-card px-5 py-3.5 flex items-center justify-between gap-3">
          <div className="text-[13px] text-[var(--ot-ink-muted)]">
            {isPdfSelection ? "Estimated PDF output" : "Estimated output"}
            {pdfPages ? ` (${pdfPages} ${pdfPages === 1 ? "page" : "pages"})` : ""}
          </div>
          <div className="text-[13.5px] font-semibold ot-tabular text-[var(--ot-ink)]">
            {formatBytes(totalBytes)} → {estimate.label}
          </div>
        </div>
      )}
    </FormShell>
  );
}

export function MetadataEditorTool({ session }: { session: ToolSessionPayload }) {
  const [fields, setFields] = useState<MetadataField[]>([]);
  const [loading, setLoading] = useState(true);
  const [query, setQuery] = useState("");
  const [removeSensitive, setRemoveSensitive] = useState(false);
  const [removeAll, setRemoveAll] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    invoke<MetadataField[]>("cmd_get_metadata", { path: session.files[0] })
      .then((res) => setFields(res))
      .catch(() => {})
      .finally(() => setLoading(false));
  }, [session.files]);

  const updateValue = (id: string, value: string) => {
    setFields((prev) => prev.map((f) => (f.id === id ? { ...f, value } : f)));
  };

  const apply = async () => {
    setBusy(true);
    await invoke("cmd_run_edit_metadata", {
      files: session.files,
      edits: fields,
      removeAll,
      removeSensitive,
    });
    closeToolSession(session.sessionId);
  };

  const visible = fields.filter((f) => {
    const q = query.trim().toLowerCase();
    if (!q) return true;
    return (
      f.key.toLowerCase().includes(q) ||
      f.group.toLowerCase().includes(q) ||
      f.value.toLowerCase().includes(q)
    );
  });

  const sensitiveCount = fields.filter((f) => f.sensitive).length;

  return (
    <FormShell
      title="Edit metadata"
      subtitle={
        session.files.length === 1
          ? fileBaseName(session.files[0])
          : `${session.files.length} files selected`
      }
      applyLabel={removeAll ? "Strip all metadata" : "Save metadata copy"}
      onApply={apply}
      onCancel={() => closeToolSession(session.sessionId)}
      busy={busy}
      footerLeft={`${fields.length} tag${fields.length === 1 ? "" : "s"} · ${sensitiveCount} sensitive`}
    >
      <div className="grid grid-cols-2 gap-2.5">
        <button
          type="button"
          onClick={() => {
            setRemoveSensitive((v) => !v);
            if (removeAll) setRemoveAll(false);
          }}
          className={`ot-btn flex items-center gap-2.5 p-3 rounded-xl border text-left ${
            removeSensitive && !removeAll
              ? "border-amber-500 bg-amber-500/10"
              : "border-[var(--ot-card-border)] bg-[var(--ot-card)]"
          }`}
        >
          <ShieldAlert className="w-4 h-4 text-amber-500 shrink-0" />
          <div>
            <div className="text-[13px] font-medium">Strip GPS & identity</div>
            <div className="text-[11px] text-[var(--ot-ink-muted)]">
              Remove location, serial numbers & author
            </div>
          </div>
        </button>

        <button
          type="button"
          onClick={() => setRemoveAll((v) => !v)}
          className={`ot-btn flex items-center gap-2.5 p-3 rounded-xl border text-left ${
            removeAll
              ? "border-rose-500 bg-rose-500/10"
              : "border-[var(--ot-card-border)] bg-[var(--ot-card)]"
          }`}
        >
          <Trash2 className="w-4 h-4 text-rose-500 shrink-0" />
          <div>
            <div className="text-[13px] font-medium">Strip ALL metadata</div>
            <div className="text-[11px] text-[var(--ot-ink-muted)]">
              Clean file with zero embedded properties
            </div>
          </div>
        </button>
      </div>

      <SidebarSection
        title="Inspect & edit fields"
        action={
          <div className="relative">
            <Search className="w-3.5 h-3.5 text-[var(--ot-ink-subtle)] absolute left-2.5 top-2 pointer-events-none" />
            <input
              type="search"
              placeholder="Filter tags…"
              spellCheck={false}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              className="ot-input pl-7 pr-2.5 py-1 text-[12px] rounded-lg border border-[var(--ot-control-border)] bg-[var(--ot-control)] w-44"
            />
          </div>
        }
      >
        <div className="ot-card overflow-hidden">
          {loading ? (
            <div className="p-6 text-center text-[13px] text-[var(--ot-ink-muted)]">
              Reading embedded tags…
            </div>
          ) : visible.length === 0 ? (
            <div className="p-6 text-center text-[13px] text-[var(--ot-ink-muted)]">
              No metadata tags found matching filter.
            </div>
          ) : (
            <div className="divide-y divide-[var(--ot-card-border)] max-h-[300px] overflow-y-auto">
              {visible.map((field) => {
                const disabled =
                  removeAll || (removeSensitive && field.sensitive) || !field.editable;
                return (
                  <div
                    key={field.id}
                    className="px-3.5 py-2 grid grid-cols-[150px_1fr] items-center gap-3 text-[12.5px]"
                  >
                    <div className="min-w-0">
                      <div className="font-medium truncate" title={field.key}>
                        {field.key}
                      </div>
                      <div className="flex items-center gap-1.5 text-[10.5px] text-[var(--ot-ink-subtle)]">
                        <span>{field.group}</span>
                        {field.sensitive && (
                          <span className="px-1 rounded bg-amber-500/15 text-amber-600 dark:text-amber-400">
                            Sensitive
                          </span>
                        )}
                      </div>
                    </div>
                    {field.editable ? (
                      <input
                        type="text"
                        spellCheck={false}
                        disabled={disabled}
                        value={removeAll || (removeSensitive && field.sensitive) ? "" : field.value}
                        placeholder={disabled ? "Removed on save" : "Empty"}
                        onChange={(e) => updateValue(field.id, e.target.value)}
                        className="ot-input w-full rounded-md border border-[var(--ot-control-border)] bg-[var(--ot-control)] px-2.5 py-1 text-[12.5px] disabled:opacity-45"
                      />
                    ) : (
                      <div className="text-[var(--ot-ink-muted)] truncate ot-tabular" title={field.value}>
                        {removeAll || (removeSensitive && field.sensitive) ? "— stripped —" : field.value}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </SidebarSection>
    </FormShell>
  );
}

export function ShiftSubtitlesTool({ session }: { session: ToolSessionPayload }) {
  const [offsetSec, setOffsetSec] = useState<number>(0);
  const [stripFormatting, setStripFormatting] = useState<boolean>(false);
  const [busy, setBusy] = useState(false);

  const subtitle =
    session.files.length === 1
      ? fileBaseName(session.files[0])
      : `${session.files.length} subtitle files`;

  const apply = async () => {
    setBusy(true);
    const offsetMs = Math.round(offsetSec * 1000);
    await invoke("cmd_run_shift_subtitles", {
      files: session.files,
      offsetMs,
      stripFormatting,
    });
    closeToolSession(session.sessionId);
  };

  return (
    <FormShell
      title="Shift subtitles"
      subtitle={subtitle}
      applyLabel="Apply shift"
      onApply={apply}
      onCancel={() => closeToolSession(session.sessionId)}
      busy={busy}
      canApply={offsetSec !== 0 || stripFormatting}
      footerLeft={
        offsetSec === 0
          ? stripFormatting
            ? "Strip tags only"
            : "Choose an offset or strip tags"
          : `Shift ${offsetSec > 0 ? "+" : ""}${offsetSec.toFixed(1)}s`
      }
    >
      <div className="ot-card p-5 space-y-3">
        <FormRow
          label="Time offset"
          htmlFor="sub-offset-sec"
          hint={offsetSec === 0 ? "No shift" : `${offsetSec > 0 ? "+" : ""}${offsetSec.toFixed(2)} s`}
        >
          <div className="flex flex-wrap gap-2 mb-2.5">
            {[-5, -1, -0.5, 0.5, 1, 5].map((delta) => (
              <button
                key={delta}
                type="button"
                onClick={() => setOffsetSec((prev) => Math.round((prev + delta) * 100) / 100)}
                className="ot-btn px-3 py-1.5 rounded-md text-[13px] border border-[var(--ot-control-border)] bg-[var(--ot-control)] ot-tabular"
              >
                {delta > 0 ? `+${delta}s` : `${delta}s`}
              </button>
            ))}
            <button
              type="button"
              onClick={() => setOffsetSec(0)}
              className="ot-btn px-3 py-1.5 rounded-md text-[13px] border border-[var(--ot-control-border)] bg-[var(--ot-control)] text-[var(--ot-ink-muted)]"
            >
              Reset
            </button>
          </div>
          <input
            id="sub-offset-sec"
            type="number"
            step={0.1}
            value={offsetSec}
            onChange={(e) => setOffsetSec(Number(e.target.value) || 0)}
            className="ot-input ot-tabular w-full rounded-lg border border-[var(--ot-control-border)] bg-[var(--ot-control)] px-3.5 py-2 text-[14px]"
          />
        </FormRow>
      </div>

      <div className="ot-card p-5 space-y-3">
        <CheckboxControl
          id="sub-strip-tags"
          label="Strip inline styling tags (HTML / ASS formatting)"
          checked={stripFormatting}
          onChange={setStripFormatting}
        />
        <div className="pt-2 flex flex-wrap gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              await invoke("cmd_run_utf8_subtitles", { files: session.files });
              closeToolSession(session.sessionId);
            }}
            className="ot-btn ot-btn-secondary px-3 py-1.5 rounded-md text-[13px] border border-[var(--ot-control-border)] bg-[var(--ot-control)]"
          >
            Re-encode to UTF-8
          </button>
          {session.files.length >= 2 && (
            <button
              type="button"
              disabled={busy}
              onClick={async () => {
                setBusy(true);
                await invoke("cmd_run_merge_subtitles", { files: session.files });
                closeToolSession(session.sessionId);
              }}
              className="ot-btn ot-btn-secondary px-3 py-1.5 rounded-md text-[13px] border border-[var(--ot-control-border)] bg-[var(--ot-control)]"
            >
              Merge bilingual ({fileBaseName(session.files[0])} + {fileBaseName(session.files[1])})
            </button>
          )}
        </div>
      </div>
    </FormShell>
  );
}

export function RotateVideoTool({ session }: { session: ToolSessionPayload }) {
  const [degrees, setDegrees] = useState<number>(90);
  const [busy, setBusy] = useState(false);

  const apply = async () => {
    setBusy(true);
    await invoke("cmd_run_rotate_video", { files: session.files, degrees });
    closeToolSession(session.sessionId);
  };

  return (
    <FormShell
      title="Rotate video"
      applyLabel={`Rotate ${degrees}°`}
      onApply={apply}
      onCancel={() => closeToolSession(session.sessionId)}
      busy={busy}
    >
      <div className="ot-card p-5 grid grid-cols-3 gap-3">
        {[
          { deg: 90, label: "90° CW" },
          { deg: 180, label: "180°" },
          { deg: 270, label: "90° CCW" },
        ].map((item) => {
          const active = degrees === item.deg;
          return (
            <button
              key={item.deg}
              type="button"
              onClick={() => setDegrees(item.deg)}
              className={`ot-btn px-4 py-3.5 rounded-xl border text-[14.5px] font-semibold ot-tabular ${
                active
                  ? "border-[var(--ot-accent)] bg-[var(--ot-accent-soft)] text-[var(--ot-accent)]"
                  : "border-[var(--ot-card-border)] bg-[var(--ot-control)]"
              }`}
            >
              {item.label}
            </button>
          );
        })}
      </div>
    </FormShell>
  );
}

export function JoinAudioTool({ session }: { session: ToolSessionPayload }) {
  const [files, setFiles] = useState<string[]>(session.files);
  const [busy, setBusy] = useState(false);

  const apply = async () => {
    setBusy(true);
    await invoke("cmd_run_join_audio", { files });
    closeToolSession(session.sessionId);
  };

  return (
    <FormShell
      title="Join audio"
      applyLabel="Join"
      onApply={apply}
      onCancel={() => closeToolSession(session.sessionId)}
      busy={busy}
      canApply={files.length >= 2}
    >
      <OrderedFileList
        files={files}
        onChange={setFiles}
        minFiles={2}
        extensions={["mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "aiff", "wma", "m4r"]}
        filterName="Audio files"
      />
    </FormShell>
  );
}

export function FadeAudioTool({ session }: { session: ToolSessionPayload }) {
  const [fadeIn, setFadeIn] = useState<number>(1.5);
  const [fadeOut, setFadeOut] = useState<number>(2.0);
  const [duration, setDuration] = useState<number>(0);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    invoke<{ duration: number }>("cmd_probe_media", { path: session.files[0] })
      .then((info) => setDuration(info.duration || 0))
      .catch(() => {});
  }, [session.files]);

  const apply = async () => {
    setBusy(true);
    await invoke("cmd_run_fade_audio", {
      file: session.files[0],
      fadeInSec: fadeIn,
      fadeOutSec: fadeOut,
      duration,
    });
    closeToolSession(session.sessionId);
  };

  return (
    <FormShell
      title="Fade audio"
      applyLabel="Apply fade"
      onApply={apply}
      onCancel={() => closeToolSession(session.sessionId)}
      busy={busy}
      canApply={fadeIn > 0 || fadeOut > 0}
      footerLeft={duration > 0 ? `Length ${duration.toFixed(1)}s` : undefined}
    >
      <div className="ot-card p-5 space-y-4">
        <NumberField
          id="fade-in-sec"
          label="Fade in"
          value={fadeIn}
          min={0}
          max={30}
          step={0.1}
          unit="s"
          onChange={(v) => setFadeIn(Math.max(0, v))}
        />
        <NumberField
          id="fade-out-sec"
          label="Fade out"
          value={fadeOut}
          min={0}
          max={30}
          step={0.1}
          unit="s"
          onChange={(v) => setFadeOut(Math.max(0, v))}
        />
      </div>
    </FormShell>
  );
}
