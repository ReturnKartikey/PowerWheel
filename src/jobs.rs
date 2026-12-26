use crate::engines::{self, ConversionRequest};
use crate::models::{CompanionPhase, CompanionStatePayload, FileFormat, JobInfo, JobStatus};
use crate::operations::file_actions;
use crate::paths::{
    file_name, output_url, sanitize_stem, stripped_base_name, unique_directory,
    validate_source_file, MAX_BATCH_FILES, MAX_INPUT_BYTES,
};
use crate::settings::{AppSettings, NotchSurface, ProgressStyle};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, Semaphore};
use uuid::Uuid;

fn paths_refer_to_same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy();
        s.strip_prefix(r"\\?\")
            .unwrap_or(&s)
            .to_ascii_lowercase()
    };
    if let (Ok(ca), Ok(cb)) = (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        norm(&ca) == norm(&cb)
    } else {
        norm(a) == norm(b)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandStatePayload {
    pub expanded: bool,
    pub style: ProgressStyle,
    pub surface: NotchSurface,
    pub companion: CompanionStatePayload,
    pub jobs: Vec<JobInfo>,
}

pub trait RunnerListener: Send + Sync + 'static {
    fn on_island_update(&self, state: &IslandStatePayload);
    fn on_island_visibility(&self, visible: bool);
}

struct InnerState {
    jobs: Vec<JobInfo>,
    cancellations: HashMap<String, Arc<AtomicBool>>,
    reserved: HashMap<String, PathBuf>,
    companion: CompanionStatePayload,
    expanded: bool,
    hide_generation: u64,
    hovering_results: bool,
}

pub type WorkFn =
    Box<dyn FnOnce(&AtomicBool, &dyn Fn(f64)) -> Result<Vec<PathBuf>, String> + Send>;

#[derive(Clone)]
pub struct JobRunner {
    rt: Handle,
    settings: Arc<RwLock<AppSettings>>,
    state: Arc<Mutex<InnerState>>,
    queue_tx: mpsc::UnboundedSender<(String, WorkFn)>,
    listeners: Arc<Mutex<Vec<Arc<dyn RunnerListener>>>>,
}

impl JobRunner {
    pub fn new(rt: Handle, settings: Arc<RwLock<AppSettings>>) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<(String, WorkFn)>();
        let state = Arc::new(Mutex::new(InnerState {
            jobs: Vec::new(),
            cancellations: HashMap::new(),
            reserved: HashMap::new(),
            companion: CompanionStatePayload {
                phase: CompanionPhase::Watching,
                gaze: 0.0,
                caption: CompanionStatePayload::caption_for(CompanionPhase::Watching).into(),
            },
            expanded: false,
            hide_generation: 0,
            hovering_results: false,
        }));

        let runner = Self {
            rt: rt.clone(),
            settings,
            state,
            queue_tx: tx,
            listeners: Arc::new(Mutex::new(Vec::new())),
        };

        let r_clone = runner.clone();
        rt.spawn(async move {
            let workers = std::thread::available_parallelism()
                .map(|n| n.get().clamp(2, 4))
                .unwrap_or(2);
            let sem = Arc::new(Semaphore::new(workers));
            while let Some((job_id, work)) = rx.recv().await {
                let permit = sem.clone().acquire_owned().await.ok();
                let r = r_clone.clone();
                let jid = job_id.clone();
                tokio::spawn(async move {
                    let cancel_flag = {
                        let s = crate::lock_or_recover(&r.state);
                        s.cancellations
                            .get(&jid)
                            .cloned()
                            .unwrap_or_else(|| Arc::new(AtomicBool::new(false)))
                    };
                    if cancel_flag.load(Ordering::Relaxed) {
                        r.finish_job(&jid, Err("Cancelled.".into()), true);
                        drop(permit);
                        return;
                    }
                    r.mark_running(&jid);

                    let r_progress = r.clone();
                    let jid_prog = jid.clone();
                    let result = tokio::task::spawn_blocking(move || {
                        let cb = |p: f64| {
                            r_progress.update_progress(&jid_prog, p);
                        };
                        work(&cancel_flag, &cb)
                    })
                    .await;

                    match result {
                        Ok(Ok(outputs)) => r.finish_job(&jid, Ok(outputs), false),
                        Ok(Err(e)) => {
                            let cancelled = e == "Cancelled.";
                            r.finish_job(&jid, Err(e), cancelled);
                        }
                        Err(e) => {
                            crate::updater::log_error("jobs", &format!("job {jid} panicked: {e}"));
                            r.finish_job(&jid, Err(format!("Worker panicked: {e}")), false)
                        }
                    }
                    drop(permit);
                });
            }
        });

        runner
    }

    pub fn add_listener(&self, listener: Arc<dyn RunnerListener>) {
        if let Ok(mut list) = self.listeners.lock() {
            list.push(listener);
        }
    }

    pub fn snapshot(&self) -> IslandStatePayload {
        let s = crate::lock_or_recover(&self.state);
        let cfg = crate::read_or_recover(&self.settings);
        IslandStatePayload {
            expanded: s.expanded,
            style: cfg.progress_style,
            surface: cfg.notch_surface,
            companion: s.companion.clone(),
            jobs: s.jobs.clone(),
        }
    }

    pub fn emit_update(&self) {
        let snap = self.snapshot();
        let listeners = self
            .listeners
            .lock()
            .map(|l| l.clone())
            .unwrap_or_default();
        for l in listeners {
            l.on_island_update(&snap);
        }
    }

    fn set_island_visible(&self, visible: bool) {
        let listeners = self
            .listeners
            .lock()
            .map(|l| l.clone())
            .unwrap_or_default();
        for l in listeners {
            l.on_island_visibility(visible);
        }
    }

    pub fn begin_watching(&self) {
        let should_show = {
            let mut s = crate::lock_or_recover(&self.state);
            if s.jobs.iter().any(|j| !j.status.is_finished()) {
                false
            } else {
                s.jobs.clear();
                s.cancellations.clear();
                s.companion = CompanionStatePayload {
                    phase: CompanionPhase::Watching,
                    gaze: 0.0,
                    caption: CompanionStatePayload::caption_for(CompanionPhase::Watching).into(),
                };
                s.expanded = true;
                s.hide_generation += 1;
                true
            }
        };
        if should_show {
            let show = crate::read_or_recover(&self.settings).show_progress_island;
            if show {
                self.set_island_visible(true);
            }
            self.emit_update();
        }
    }

    pub fn watch_wheel(&self, label: Option<&str>, direction: f64) {
        let show = {
            let mut s = crate::lock_or_recover(&self.state);
            if !s.jobs.is_empty() {
                return;
            }
            s.companion.phase = CompanionPhase::Watching;
            s.companion.gaze = direction.clamp(-1.0, 1.0);
            s.companion.caption = match label {
                Some(l) => format!("Looking at {l}"),
                None => CompanionStatePayload::caption_for(CompanionPhase::Watching).to_string(),
            };
            let cfg = crate::read_or_recover(&self.settings);
            cfg.show_progress_island && cfg.progress_style == ProgressStyle::Pill
        };
        if show {
            self.set_island_visible(true);
        }
        self.emit_update();
    }

    pub fn end_watching(&self) {
        let should_hide = {
            let mut s = crate::lock_or_recover(&self.state);
            if s.jobs.is_empty() {
                s.expanded = false;
                true
            } else {
                false
            }
        };
        if should_hide {
            self.emit_update();
            let runner = self.clone();
            let state = self.state.clone();
            self.rt.spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(240)).await;
                let hide = {
                    let s = crate::lock_or_recover(&state);
                    !s.expanded && s.jobs.is_empty()
                };
                if hide {
                    runner.set_island_visible(false);
                }
            });
        }
    }

    pub fn convert_files(&self, raw_paths: Vec<String>, target: FileFormat) {
        if raw_paths.is_empty() || raw_paths.len() > MAX_BATCH_FILES {
            return;
        }
        let cfg = crate::read_or_recover(&self.settings).clone();
        for raw in raw_paths {
            let path = PathBuf::from(&raw);
            let title = format!("Converting to {}", target.display_name());
            let detail = file_name(&path);
            let symbol = target.category().symbol().to_string();

            let valid_src = match validate_source_file(&path, MAX_INPUT_BYTES) {
                Ok(p) => p,
                Err(msg) => {
                    self.enqueue(&title, &detail, &symbol, Box::new(move |_, _| Err(msg)));
                    continue;
                }
            };
            let Some(source_fmt) = FileFormat::detect(&valid_src) else {
                let msg = format!("Unsupported file type: {}", file_name(&valid_src));
                self.enqueue(&title, &detail, &symbol, Box::new(move |_, _| Err(msg)));
                continue;
            };

            let out_dir = cfg
                .output_location
                .resolve_dir(&valid_src, &cfg.custom_output_dir);
            let reserved_names: HashSet<String> = {
                let s = crate::lock_or_recover(&self.state);
                s.reserved
                    .values()
                    .filter(|p| p.parent() == Some(out_dir.as_path()))
                    .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                    .collect()
            };
            let is_multi_page_pdf_img = source_fmt == FileFormat::Pdf
                && matches!(target, FileFormat::Jpg | FileFormat::Png)
                && crate::operations::pdf_ops::pdf_page_count(&valid_src).unwrap_or(1) > 1;
            let dest = if is_multi_page_pdf_img {
                let stem = sanitize_stem(&stripped_base_name(&file_name(&valid_src)));
                let mut folder_dest =
                    unique_directory(&out_dir, &format!("{stem} ({})", target.display_name()));
                let mut bump = 2usize;
                while folder_dest
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| reserved_names.contains(n))
                    .unwrap_or(false)
                {
                    folder_dest = unique_directory(
                        &out_dir,
                        &format!("{stem} ({}) {bump}", target.display_name()),
                    );
                    bump += 1;
                }
                folder_dest
            } else {
                output_url(&valid_src, target, &out_dir, &reserved_names)
            };
            let cfg_clone = cfg.clone();

            let input_bytes = std::fs::metadata(&valid_src).map(|m| m.len()).ok();
            self.enqueue_with_reserved(
                &title,
                &detail,
                &symbol,
                Some(dest.clone()),
                input_bytes,
                Box::new(move |cancel, on_progress| {
                    let out = engines::convert_file(ConversionRequest {
                        source: &valid_src,
                        source_format: source_fmt,
                        target,
                        destination: &dest,
                        settings: &cfg_clone,
                        cancel,
                        on_progress,
                    })?;

                    if cfg_clone.delete_original_after_conversion
                        && !paths_refer_to_same_path(&out, &valid_src)
                        && out
                            .metadata()
                            .map(|m| m.is_file() && m.len() > 0)
                            .unwrap_or(false)
                    {
                        match file_actions::move_to_recycle_bin(&valid_src) {
                            Ok(()) => crate::updater::log_info(
                                "recycle",
                                &format!("moved original {} to Recycle Bin", file_name(&valid_src)),
                            ),
                            Err(err) => crate::updater::log_warn(
                                "recycle",
                                &format!(
                                    "failed moving {} to Recycle Bin: {err}",
                                    file_name(&valid_src)
                                ),
                            ),
                        }
                    }

                    Ok(vec![out])
                }),
            );
        }
    }

    pub fn enqueue(&self, title: &str, detail: &str, symbol: &str, work: WorkFn) -> String {
        self.enqueue_with_reserved(title, detail, symbol, None, None, work)
    }

    pub fn enqueue_with_input_bytes(
        &self,
        title: &str,
        detail: &str,
        symbol: &str,
        input_bytes: Option<u64>,
        work: WorkFn,
    ) -> String {
        self.enqueue_with_reserved(title, detail, symbol, None, input_bytes, work)
    }

    fn enqueue_with_reserved(
        &self,
        title: &str,
        detail: &str,
        symbol: &str,
        reserved_dest: Option<PathBuf>,
        input_bytes: Option<u64>,
        work: WorkFn,
    ) -> String {
        let id = Uuid::new_v4().to_string();
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut s = crate::lock_or_recover(&self.state);
            s.jobs.retain(|j| !j.status.is_finished());
            if let Some(dest) = reserved_dest {
                s.reserved.insert(id.clone(), dest);
            }
            s.cancellations.insert(id.clone(), cancel);
            s.jobs.push(JobInfo {
                id: id.clone(),
                title: title.to_string(),
                detail: detail.to_string(),
                symbol: symbol.to_string(),
                progress: 0.0,
                status: JobStatus::Waiting,
                outputs: vec![],
                input_bytes,
                output_bytes: None,
            });
            s.companion = CompanionStatePayload {
                phase: CompanionPhase::Received,
                gaze: 0.0,
                caption: CompanionStatePayload::caption_for(CompanionPhase::Received).into(),
            };
            s.expanded = true;
            s.hide_generation += 1;
        }
        if crate::read_or_recover(&self.settings).show_progress_island {
            self.set_island_visible(true);
        }
        self.emit_update();

        let state_arc = self.state.clone();
        let runner = self.clone();
        self.rt.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(420)).await;
            let mut changed = false;
            {
                let mut s = crate::lock_or_recover(&state_arc);
                if s.companion.phase == CompanionPhase::Received
                    && s.jobs.iter().any(|j| !j.status.is_finished())
                {
                    s.companion = CompanionStatePayload {
                        phase: CompanionPhase::Processing,
                        gaze: 0.0,
                        caption: CompanionStatePayload::caption_for(CompanionPhase::Processing)
                            .into(),
                    };
                    changed = true;
                }
            }
            if changed {
                runner.emit_update();
            }
        });

        let _ = self.queue_tx.send((id.clone(), work));
        id
    }

    fn mark_running(&self, id: &str) {
        {
            let mut s = crate::lock_or_recover(&self.state);
            if let Some(j) = s.jobs.iter_mut().find(|j| j.id == id) {
                j.status = JobStatus::Running;
                crate::updater::log_info(
                    "jobs",
                    &format!("start id={id} title='{}' file='{}'", j.title, j.detail),
                );
            }
            if s.companion.phase != CompanionPhase::Processing {
                s.companion = CompanionStatePayload {
                    phase: CompanionPhase::Processing,
                    gaze: 0.0,
                    caption: CompanionStatePayload::caption_for(CompanionPhase::Processing).into(),
                };
            }
        }
        self.emit_update();
    }

    fn update_progress(&self, id: &str, progress: f64) {
        let changed = {
            let mut s = crate::lock_or_recover(&self.state);
            if let Some(j) = s.jobs.iter_mut().find(|j| j.id == id) {
                if !j.status.is_finished() && progress.is_finite() {
                    let clamped = progress.clamp(0.0, 1.0);
                    if (clamped - j.progress).abs() >= 0.015 || clamped >= 1.0 {
                        j.progress = clamped;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            }
        };
        if changed {
            self.emit_update();
        }
    }

    fn finish_job(&self, id: &str, res: Result<Vec<PathBuf>, String>, cancelled: bool) {
        let mut reveal_paths: Vec<PathBuf> = Vec::new();
        let all_done_and_ok;
        {
            let mut s = crate::lock_or_recover(&self.state);
            s.reserved.remove(id);
            if let Some(j) = s.jobs.iter_mut().find(|j| j.id == id) {
                match res {
                    Ok(outs) => {
                        crate::updater::log_info(
                            "jobs",
                            &format!("done id={id} title='{}' outputs={}", j.title, outs.len()),
                        );
                        j.outputs = outs
                            .iter()
                            .map(|p| p.to_string_lossy().to_string())
                            .collect();
                        let out_sum: u64 = outs
                            .iter()
                            .filter_map(|p| std::fs::metadata(p).ok())
                            .filter(|m| m.is_file())
                            .map(|m| m.len())
                            .sum();
                        if out_sum > 0 {
                            j.output_bytes = Some(out_sum);
                        }
                        j.progress = 1.0;
                        j.status = JobStatus::Done;
                        reveal_paths = outs;
                    }
                    Err(_) if cancelled => {
                        crate::updater::log_info(
                            "jobs",
                            &format!("cancelled id={id} title='{}'", j.title),
                        );
                        j.status = JobStatus::Cancelled;
                    }
                    Err(msg) => {
                        crate::updater::log_error(
                            "jobs",
                            &format!("failed id={id} title='{}' file='{}': {msg}", j.title, j.detail),
                        );
                        j.status = JobStatus::Failed { message: msg };
                    }
                }
            }
            let any_running = s.jobs.iter().any(|j| !j.status.is_finished());
            let any_failed = s
                .jobs
                .iter()
                .any(|j| matches!(j.status, JobStatus::Failed { .. }));
            let any_cancelled = s.jobs.iter().any(|j| j.status == JobStatus::Cancelled);

            if any_running {
                s.companion = CompanionStatePayload {
                    phase: CompanionPhase::Processing,
                    gaze: 0.0,
                    caption: CompanionStatePayload::caption_for(CompanionPhase::Processing).into(),
                };
                all_done_and_ok = false;
            } else if any_failed {
                s.companion = CompanionStatePayload {
                    phase: CompanionPhase::Failed,
                    gaze: 0.0,
                    caption: CompanionStatePayload::caption_for(CompanionPhase::Failed).into(),
                };
                all_done_and_ok = false;
            } else if any_cancelled {
                s.companion = CompanionStatePayload {
                    phase: CompanionPhase::Cancelled,
                    gaze: 0.0,
                    caption: CompanionStatePayload::caption_for(CompanionPhase::Cancelled).into(),
                };
                all_done_and_ok = true;
            } else {
                s.companion = CompanionStatePayload {
                    phase: CompanionPhase::Delivering,
                    gaze: 0.0,
                    caption: CompanionStatePayload::caption_for(CompanionPhase::Delivering).into(),
                };
                all_done_and_ok = true;
            }
        }

        if !reveal_paths.is_empty() {
            let reveal = crate::read_or_recover(&self.settings).reveal_in_explorer;
            let all_finished = {
                let s = crate::lock_or_recover(&self.state);
                s.jobs.iter().all(|j| j.status.is_finished())
            };
            if reveal && all_finished {
                let _ = file_actions::reveal_in_explorer(&reveal_paths);
            }
        }

        self.emit_update();

        let state_arc = self.state.clone();
        let runner_deliver = self.clone();
        let delivering = {
            let s = crate::lock_or_recover(&state_arc);
            s.companion.phase == CompanionPhase::Delivering
        };
        if delivering {
            self.rt.spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(480)).await;
                let mut emit = false;
                {
                    let mut s = crate::lock_or_recover(&state_arc);
                    if s.companion.phase == CompanionPhase::Delivering {
                        s.companion = CompanionStatePayload {
                            phase: CompanionPhase::Success,
                            gaze: 0.0,
                            caption: CompanionStatePayload::caption_for(CompanionPhase::Success)
                                .into(),
                        };
                        emit = true;
                    }
                }
                if emit {
                    runner_deliver.emit_update();
                }
            });
        }

        if all_done_and_ok {
            self.schedule_hide();
        }
    }

    pub fn cancel_job(&self, id: &str) {
        {
            let mut s = crate::lock_or_recover(&self.state);
            if let Some(flag) = s.cancellations.get(id) {
                flag.store(true, Ordering::Relaxed);
            }
            if let Some(j) = s
                .jobs
                .iter_mut()
                .find(|j| j.id == id && !j.status.is_finished())
            {
                j.status = JobStatus::Cancelled;
            }
            s.companion = CompanionStatePayload {
                phase: CompanionPhase::Cancelled,
                gaze: 0.0,
                caption: CompanionStatePayload::caption_for(CompanionPhase::Cancelled).into(),
            };
        }
        self.emit_update();
        self.schedule_hide();
    }

    pub fn cancel_all(&self) {
        {
            let mut s = crate::lock_or_recover(&self.state);
            for flag in s.cancellations.values() {
                flag.store(true, Ordering::Relaxed);
            }
            s.jobs.clear();
            s.cancellations.clear();
            s.reserved.clear();
            s.expanded = false;
        }
        self.emit_update();
        self.set_island_visible(false);
    }

    pub fn dismiss_all(&self) {
        {
            let mut s = crate::lock_or_recover(&self.state);
            s.jobs.clear();
            s.cancellations.clear();
            s.reserved.clear();
            s.expanded = false;
            s.hide_generation += 1;
        }
        self.emit_update();
        let runner = self.clone();
        self.rt.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(240)).await;
            runner.set_island_visible(false);
        });
    }

    pub fn set_hover_results(&self, hovering: bool) {
        {
            let mut s = crate::lock_or_recover(&self.state);
            s.hovering_results = hovering;
            if hovering {
                s.hide_generation += 1;
            }
        }
        if !hovering {
            self.schedule_hide();
        }
    }

    fn schedule_hide(&self) {
        let (gen_val, delay_ms) = {
            let mut s = crate::lock_or_recover(&self.state);
            if s.jobs.is_empty()
                || !s.jobs.iter().all(|j| j.status.is_finished())
                || s.jobs
                    .iter()
                    .any(|j| matches!(j.status, JobStatus::Failed { .. }))
            {
                return;
            }
            let style = crate::read_or_recover(&self.settings).progress_style;
            if style == ProgressStyle::Card && s.hovering_results {
                return;
            }
            s.hide_generation += 1;
            (
                s.hide_generation,
                if style == ProgressStyle::Pill {
                    2800
                } else {
                    8000
                },
            )
        };

        let state_arc = self.state.clone();
        let runner = self.clone();
        self.rt.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
            let should_hide = {
                let mut s = crate::lock_or_recover(&state_arc);
                if s.hide_generation == gen_val
                    && s.jobs.iter().all(|j| j.status.is_finished())
                    && !s
                        .jobs
                        .iter()
                        .any(|j| matches!(j.status, JobStatus::Failed { .. }))
                {
                    s.expanded = false;
                    true
                } else {
                    false
                }
            };
            if should_hide {
                runner.emit_update();
                tokio::time::sleep(std::time::Duration::from_millis(240)).await;
                let still_hidden = {
                    let mut s = crate::lock_or_recover(&state_arc);
                    if !s.expanded && s.hide_generation == gen_val {
                        s.jobs.clear();
                        s.cancellations.clear();
                        true
                    } else {
                        false
                    }
                };
                if still_hidden {
                    runner.set_island_visible(false);
                }
            }
        });
    }
}

pub const DONE_TITLE_MAP: &[(&str, &str)] = &[
    ("Converting to", "Converted to"),
    ("Merging", "Merged"),
    ("Splitting", "Split"),
    ("Organizing", "Organized"),
    ("Compressing", "Compressed"),
    ("Trimming", "Trimmed"),
    ("Cropping", "Cropped"),
    ("Resizing", "Resized"),
    ("Rotating", "Rotated"),
    ("Joining", "Joined"),
    ("Normalizing", "Normalized"),
    ("Redacting", "Redacted"),
    ("Creating", "Created"),
    ("Adding background", "Framed"),
    ("Editing", "Edited"),
    ("Bleeping", "Bleeped"),
    ("Extracting", "Extracted"),
    ("Zipping", "Zipped"),
    ("Muting", "Muted"),
    ("Fading", "Faded"),
    ("Shifting", "Shifted"),
    ("Changing speed", "Changed speed"),
    ("Saving frames", "Saved frames"),
    ("Duplicate", "Duplicated"),
];

pub const FAIL_TITLE_MAP: &[(&str, &str)] = &[
    ("Converting to", "Couldn't convert to"),
    ("Merging", "Couldn't merge"),
    ("Splitting", "Couldn't split"),
    ("Organizing", "Couldn't organize"),
    ("Compressing", "Couldn't compress"),
    ("Trimming", "Couldn't trim"),
    ("Cropping", "Couldn't crop"),
    ("Resizing", "Couldn't resize"),
    ("Rotating", "Couldn't rotate"),
    ("Joining", "Couldn't join"),
    ("Normalizing", "Couldn't normalize"),
    ("Redacting", "Couldn't redact"),
    ("Creating", "Couldn't create"),
    ("Adding background", "Couldn't frame"),
    ("Editing", "Couldn't edit"),
    ("Bleeping", "Couldn't bleep"),
    ("Extracting", "Couldn't extract"),
    ("Zipping", "Couldn't zip"),
    ("Muting", "Couldn't mute"),
    ("Fading", "Couldn't fade"),
    ("Shifting", "Couldn't shift"),
    ("Changing speed", "Couldn't change speed"),
    ("Saving frames", "Couldn't save frames"),
    ("Duplicate", "Couldn't duplicate"),
];

fn replace_leading(title: &str, pairs: &[(&str, &str)]) -> String {
    for (from, to) in pairs {
        if let Some(rest) = title.strip_prefix(from) {
            return format!("{to}{rest}");
        }
    }
    title.to_string()
}

pub fn job_display_title(job: &JobInfo) -> String {
    match &job.status {
        JobStatus::Failed { .. } => replace_leading(&job.title, FAIL_TITLE_MAP),
        JobStatus::Done => replace_leading(&job.title, DONE_TITLE_MAP),
        JobStatus::Cancelled => "Cancelled".to_string(),
        _ => job.title.clone(),
    }
}

pub fn job_display_detail(job: &JobInfo) -> String {
    match &job.status {
        JobStatus::Failed { message } => message.clone(),
        JobStatus::Done => job.detail.clone(),
        JobStatus::Cancelled => format!("Cancelled · {}", job.detail),
        JobStatus::Waiting => format!("Waiting · {}", job.detail),
        JobStatus::Running => job.detail.clone(),
    }
}
