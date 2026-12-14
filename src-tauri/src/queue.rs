use crate::domain::{
    AppError, Conflict, MediaInfo, Options, Output, PlaylistItem, Progress, Result, Settings,
    Source, Stage, Task, now,
};
use crate::runtime::Runtime;
use crate::storage::Store;
use crate::{downloader, multimedia, music, pipeline, validate};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub media_key: String,
    pub options: Options,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub paused: bool,
    pub tasks: Vec<Task>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Intent {
    Run,
    Pause,
    Cancel,
}

struct Running {
    cancel: CancellationToken,
    intent: Intent,
    last_event: Option<Instant>,
}

#[derive(Default)]
struct Queue {
    paused: bool,
    tasks: Vec<Task>,
    running: HashMap<String, Running>,
}

#[derive(Default)]
struct Gate {
    active: AtomicUsize,
    changed: Notify,
}

impl Gate {
    async fn enter<'a>(
        &'a self,
        capacity: impl Fn() -> usize,
        cancel: &CancellationToken,
    ) -> Result<Permit<'a>> {
        loop {
            let notified = self.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self
                .active
                .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                    (count < capacity()).then_some(count + 1)
                })
                .is_ok()
            {
                return Ok(Permit(self));
            }
            tokio::select! {
                _ = cancel.cancelled() => return Err(AppError::new("cancelled")),
                _ = &mut notified => {}
            }
        }
    }
}

struct Permit<'a>(&'a Gate);

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::AcqRel);
        self.0.changed.notify_waiters();
    }
}

pub struct Core {
    app: AppHandle,
    pub store: Store,
    pub runtime: Runtime,
    pub data: PathBuf,
    pub jobs: PathBuf,
    settings: RwLock<Settings>,
    queue: Mutex<Queue>,
    analyses: Mutex<HashMap<String, CancellationToken>>,
    media: Mutex<VecDeque<(Instant, MediaInfo)>>,
    previews: Mutex<VecDeque<(String, String)>>,
    network: Gate,
    encode: Gate,
    stop: CancellationToken,
    closing: AtomicBool,
    finished: Notify,
    log_lock: Mutex<()>,
}

impl Core {
    pub fn new(
        app: AppHandle,
        data: PathBuf,
        cache: PathBuf,
        root: PathBuf,
        folder: PathBuf,
    ) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&data).map_err(|_| AppError::new("storage"))?;
        let jobs = cache.join("jobs");
        std::fs::create_dir_all(&jobs).map_err(|_| AppError::new("storage"))?;
        let store = Store::open(&data.join("state.sqlite3"))?;
        let mut settings = store.settings()?;
        if settings.folder.as_os_str().is_empty() {
            std::fs::create_dir_all(&folder).map_err(|_| AppError::new("write"))?;
            settings.folder = folder;
            store.save_settings(&settings)?;
        }
        let mut tasks = store.load_tasks()?;
        let mut repaired = Vec::new();
        for task in &mut tasks {
            if task.stage.active() || task.stage == Stage::Queued {
                task.stage = Stage::Interrupted;
                task.progress = Progress::default();
                repaired.push(task.clone());
            }
        }
        store.save_tasks(&repaired, settings.history)?;
        let runtime = Runtime::new(root, cache, data.join("components"))?;
        Ok(Arc::new(Self {
            app,
            store,
            runtime,
            data,
            jobs,
            settings: RwLock::new(settings),
            queue: Mutex::new(Queue {
                tasks,
                ..Queue::default()
            }),
            analyses: Mutex::default(),
            media: Mutex::default(),
            previews: Mutex::default(),
            network: Gate::default(),
            encode: Gate::default(),
            stop: CancellationToken::new(),
            closing: AtomicBool::new(false),
            finished: Notify::new(),
            log_lock: Mutex::new(()),
        }))
    }

    pub fn token(&self) -> CancellationToken {
        self.stop.child_token()
    }

    pub fn settings(&self) -> Settings {
        self.settings
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn save(self: &Arc<Self>, settings: Settings) -> Result<()> {
        settings.validate()?;
        let previous = self.settings();
        for (current, before) in [
            (Some(&settings.folder), Some(&previous.folder)),
            (
                settings.audio_folder.as_ref(),
                previous.audio_folder.as_ref(),
            ),
            (
                settings.video_folder.as_ref(),
                previous.video_folder.as_ref(),
            ),
        ] {
            if current != before
                && let Some(folder) = current
            {
                validate::output_folder(folder)?;
            }
        }
        self.store.save_settings(&settings)?;
        *self
            .settings
            .write()
            .unwrap_or_else(|error| error.into_inner()) = settings;
        self.network.changed.notify_waiters();
        self.encode.changed.notify_waiters();
        self.pump();
        Ok(())
    }

    pub fn snapshot(&self) -> Snapshot {
        let queue = lock(&self.queue);
        Snapshot {
            paused: queue.paused,
            tasks: queue.tasks.clone(),
        }
    }

    fn emit_state(&self) {
        let _ = self.app.emit("queue-updated", self.snapshot());
    }

    pub fn has_running(&self) -> bool {
        let queue = lock(&self.queue);
        !queue.running.is_empty() || queue.tasks.iter().any(|task| task.stage == Stage::Queued)
    }

    pub fn has_inflight(&self) -> bool {
        !lock(&self.queue).running.is_empty() || !lock(&self.analyses).is_empty()
    }

    fn cache_media(&self, info: MediaInfo) -> MediaInfo {
        let mut cache = lock(&self.media);
        cache.push_front((Instant::now(), info.clone()));
        cache.truncate(64);
        info
    }

    fn cached(&self, key: &str) -> Result<MediaInfo> {
        lock(&self.media)
            .iter()
            .find(|(time, info)| key == info.key && time.elapsed() < Duration::from_secs(30 * 60))
            .map(|(_, info)| info.clone())
            .ok_or_else(|| AppError::new("expired"))
    }

    pub async fn analyze(&self, request_id: String, source: Source) -> Result<MediaInfo> {
        if request_id.len() > 80 {
            return Err(AppError::new("invalidOptions"));
        }
        let (source, track) = match source {
            Source::Remote { url } => {
                let url = validate::media_url(&url)?;
                (
                    Source::Remote {
                        url: url.to_string(),
                    },
                    music::TrackLink::parse(&url)?,
                )
            }
            Source::Local { path } => (
                Source::Local {
                    path: validate::display_path(&validate::local_media(&path)?),
                },
                None,
            ),
        };
        if matches!(source, Source::Remote { .. }) {
            let cache = lock(&self.media);
            if let Some((_, info)) = cache.iter().find(|(time, info)| {
                let complete_track = info.track_details.is_some()
                    && (info.track_audio.is_some()
                        || (info.track_preview_only && info.author.is_some()));
                info.source == source
                    && (info.track_url.is_none() || complete_track)
                    && time.elapsed() < Duration::from_secs(5 * 60)
            }) {
                return Ok(info.clone());
            }
        }
        let token = self.begin_analysis(&request_id)?;
        let result = match (&source, track) {
            (_, Some(track)) => track.analyze(source.clone(), &self.runtime, &token).await,
            (Source::Remote { url }, None) => {
                match downloader::analyze(&self.runtime, url, &self.settings(), &token).await {
                    Ok(mut media) => {
                        multimedia::enrich_remote(&self.runtime, &mut media, &token).await;
                        Ok(media)
                    }
                    Err(error) => Err(error),
                }
            }
            (Source::Local { path }, None) => {
                multimedia::open_local(&self.runtime, path, &token).await
            }
        };
        lock(&self.analyses).remove(&request_id);
        if token.is_cancelled() {
            return Err(AppError::new("cancelled"));
        }
        match result {
            Ok(info) => Ok(self.cache_media(info)),
            Err(error) => {
                self.log("analysis", &error.code);
                Err(error)
            }
        }
    }

    pub async fn track_versions(&self, id: String, key: &str) -> Result<Vec<MediaInfo>> {
        let original = self.cached(key)?;
        let token = self.begin_analysis(&id)?;
        let result = music::alternatives(&original, &self.runtime, &token).await;
        lock(&self.analyses).remove(&id);
        Ok(result?
            .into_iter()
            .map(|item| self.cache_media(item))
            .collect())
    }

    pub async fn playlist(&self, id: String, url: &str) -> Result<Vec<PlaylistItem>> {
        if music::is_catalog(&validate::media_url(url)?) {
            return Err(AppError::new("trackLink"));
        }
        let token = self.begin_analysis(&id)?;
        let result = downloader::playlist(&self.runtime, url, &self.settings(), &token).await;
        lock(&self.analyses).remove(&id);
        result
    }

    pub fn track_url(&self, key: &str, audio: bool) -> Result<String> {
        let info = self.cached(key)?;
        if audio {
            info.track_audio.map(|source| source.url)
        } else {
            info.track_url
        }
        .ok_or_else(|| AppError::new("trackLink"))
    }

    fn begin_analysis(&self, id: &str) -> Result<CancellationToken> {
        let mut analyses = lock(&self.analyses);
        if id.len() > 80 || analyses.len() >= 4 || analyses.contains_key(id) {
            return Err(AppError::new("busy"));
        }
        let token = self.token();
        analyses.insert(id.into(), token.clone());
        Ok(token)
    }

    pub fn cancel_analysis(&self, id: &str) {
        if let Some(token) = lock(&self.analyses).get(id) {
            token.cancel();
        }
    }

    pub async fn preview(&self, key: &str, index: usize, time: Option<f64>) -> Result<String> {
        let info = self.cached(key)?;
        if time.is_some_and(|time| {
            !time.is_finite()
                || time < 0.0
                || info.duration.is_some_and(|duration| time >= duration)
        }) {
            return Err(AppError::new("invalidRange"));
        }
        let cache_key = format!("{key}-{index}-{time:?}");
        if let Some((_, image)) = lock(&self.previews).iter().find(|(id, _)| id == &cache_key) {
            return Ok(image.clone());
        }
        let token = self.token();
        let _permit = self
            .network
            .enter(|| self.settings().downloads, &token)
            .await?;
        let image = match &info.source {
            Source::Local { path } => {
                multimedia::preview(&self.runtime, path, time, &token).await?
            }
            Source::Remote { .. } => {
                let thumb = info
                    .thumbnails
                    .get(index)
                    .ok_or_else(|| AppError::new("noImage"))?;
                let work = tempfile::tempdir_in(self.runtime.cache())
                    .map_err(|_| AppError::new("write"))?;
                let file =
                    multimedia::get_image(&self.runtime, &thumb.url, work.path(), &token).await?;
                multimedia::preview(&self.runtime, &file, None, &token).await?
            }
        };
        let mut cache = lock(&self.previews);
        cache.push_front((cache_key, image.clone()));
        cache.truncate(12);
        Ok(image)
    }

    pub async fn create(self: &Arc<Self>, drafts: Vec<Draft>) -> Result<Vec<String>> {
        if drafts.is_empty() || drafts.len() > 64 {
            return Err(AppError::new("invalidOptions"));
        }
        let settings = self.settings();
        let mut tasks = Vec::with_capacity(drafts.len());
        for draft in drafts {
            let info = self.cached(&draft.media_key)?;
            let spec =
                pipeline::prepare(&self.runtime, &info, draft.options, &self.token()).await?;
            let created = now();
            tasks.push(Task {
                id: uuid::Uuid::new_v4().to_string(),
                created,
                updated: created,
                order: 0,
                stage: Stage::Queued,
                spec,
                progress: Progress::default(),
                output: None,
                error: None,
            });
        }
        let ids = tasks.iter().map(|task| task.id.clone()).collect();
        {
            let mut queue = lock(&self.queue);
            if queue
                .tasks
                .iter()
                .filter(|task| task.stage.active() || task.stage == Stage::Queued)
                .count()
                + tasks.len()
                > 256
            {
                return Err(AppError::new("busy"));
            }
            let next = queue.tasks.iter().map(|task| task.order).max().unwrap_or(0) + 1;
            for (i, task) in tasks.iter_mut().enumerate() {
                task.order = next + i as i64;
            }
            self.store.save_tasks(&tasks, settings.history)?;
            queue.tasks.extend(tasks);
        }
        self.emit_state();
        self.pump();
        Ok(ids)
    }

    pub fn queue_paused(self: &Arc<Self>, paused: bool) {
        lock(&self.queue).paused = paused;
        self.emit_state();
        self.pump();
    }

    pub fn move_task(self: &Arc<Self>, id: &str, direction: i8) -> Result<()> {
        let record = self.settings().history;
        {
            let mut queue = lock(&self.queue);
            let mut waiting: Vec<_> = queue
                .tasks
                .iter()
                .enumerate()
                .filter(|(_, task)| task.stage == Stage::Queued)
                .map(|(index, _)| index)
                .collect();
            waiting.sort_by_key(|index| queue.tasks[*index].order);
            let position = waiting
                .iter()
                .position(|index| queue.tasks[*index].id == id)
                .ok_or_else(|| AppError::new("task"))?;
            let target = position as isize + direction.signum() as isize;
            if target < 0 || target >= waiting.len() as isize {
                return Ok(());
            }
            let left_index = waiting[position];
            let right_index = waiting[target as usize];
            let mut left = queue.tasks[left_index].clone();
            let mut right = queue.tasks[right_index].clone();
            std::mem::swap(&mut left.order, &mut right.order);
            self.store
                .save_tasks(&[left.clone(), right.clone()], record)?;
            queue.tasks[left_index] = left;
            queue.tasks[right_index] = right;
        }
        self.emit_state();
        Ok(())
    }

    pub fn action(self: &Arc<Self>, id: &str, action: &str) -> Result<()> {
        let settings = self.settings();
        let mut cleanup = false;
        {
            let mut queue = lock(&self.queue);
            let index = queue
                .tasks
                .iter()
                .position(|task| task.id == id)
                .ok_or_else(|| AppError::new("task"))?;
            let task = &queue.tasks[index];
            let mut next = task.clone();
            match action {
                "cancel" | "pause" if task.stage.active() => {
                    let pause = action == "pause";
                    if pause
                        && (!settings.resume
                            || task.stage != Stage::Downloading
                            || !matches!(task.spec.source, Source::Remote { .. })
                            || matches!(
                                task.spec.options.mode,
                                crate::domain::Mode::Thumbnail | crate::domain::Mode::Subtitle
                            ))
                    {
                        return Err(AppError::new("notResumable"));
                    }
                    if pause {
                        next.stage = Stage::Pausing;
                        next.progress = Progress::default();
                        self.store
                            .save_tasks(std::slice::from_ref(&next), settings.history)?;
                    }
                    let run = queue
                        .running
                        .get_mut(id)
                        .ok_or_else(|| AppError::new("task"))?;
                    run.intent = if pause { Intent::Pause } else { Intent::Cancel };
                    run.cancel.cancel();
                    queue.tasks[index] = next;
                }
                "cancel"
                    if matches!(
                        task.stage,
                        Stage::Queued | Stage::Paused | Stage::Interrupted
                    ) =>
                {
                    next.stage = Stage::Cancelled;
                    next.updated = now();
                    next.progress = Progress::default();
                    self.store
                        .save_tasks(std::slice::from_ref(&next), settings.history)?;
                    queue.tasks[index] = next;
                    cleanup = true;
                }
                "retry" if task.stage.retryable() => {
                    next.stage = Stage::Queued;
                    next.options_no_replace();
                    next.progress = Progress::default();
                    next.output = None;
                    next.error = None;
                    next.updated = now();
                    self.store
                        .save_tasks(std::slice::from_ref(&next), settings.history)?;
                    queue.tasks[index] = next;
                }
                "remove" if task.stage.removable() => {
                    self.store.remove_tasks(&[id.into()])?;
                    queue.tasks.remove(index);
                    cleanup = true;
                }
                _ => return Err(AppError::new("task")),
            }
        }
        if cleanup {
            remove_work(&self.jobs, id);
        }
        self.emit_state();
        self.pump();
        Ok(())
    }

    pub fn clear_history(&self) -> Result<()> {
        let removed: Vec<_>;
        {
            let mut queue = lock(&self.queue);
            let finished = |task: &Task| {
                matches!(
                    task.stage,
                    Stage::Completed | Stage::Failed | Stage::Cancelled
                )
            };
            removed = queue
                .tasks
                .iter()
                .filter(|task| finished(task))
                .map(|task| task.id.clone())
                .collect();
            self.store.remove_tasks(&removed)?;
            queue.tasks.retain(|task| !finished(task));
        }
        for id in removed {
            remove_work(&self.jobs, &id);
        }
        self.emit_state();
        Ok(())
    }

    pub fn output(&self, id: &str) -> Result<Output> {
        let queue = lock(&self.queue);
        let output = queue
            .tasks
            .iter()
            .find(|task| task.id == id)
            .and_then(|task| task.output.clone())
            .ok_or_else(|| AppError::new("missingFile"))?;
        if !output.path.is_file() {
            return Err(AppError::new("missingFile"));
        }
        Ok(output)
    }

    fn pump(self: &Arc<Self>) {
        if self.closing.load(Ordering::Acquire) {
            return;
        }
        let settings = self.settings();
        let mut ready = Vec::new();
        {
            let mut queue = lock(&self.queue);
            if queue.paused || self.closing.load(Ordering::Acquire) {
                return;
            }
            let slots = (settings.downloads + settings.encodes).saturating_sub(queue.running.len());
            let mut order: Vec<_> = queue
                .tasks
                .iter()
                .enumerate()
                .filter(|(_, task)| task.stage == Stage::Queued)
                .map(|(index, task)| (task.order, index))
                .collect();
            order.sort_unstable();
            for (_, index) in order.into_iter().take(slots) {
                let mut task = queue.tasks[index].clone();
                task.stage = Stage::Preparing;
                if let Err(error) = self
                    .store
                    .save_tasks(std::slice::from_ref(&task), settings.history)
                {
                    self.log("queue", &error.code);
                    continue;
                }
                let token = self.token();
                queue.running.insert(
                    task.id.clone(),
                    Running {
                        intent: Intent::Run,
                        cancel: token.clone(),
                        last_event: None,
                    },
                );
                queue.tasks[index] = task.clone();
                ready.push((task, token));
            }
        }
        if !ready.is_empty() {
            self.emit_state();
        }
        for (task, token) in ready {
            let core = Arc::clone(self);
            tauri::async_runtime::spawn(async move {
                core.worker(task, token).await;
            });
        }
    }

    async fn worker(self: Arc<Self>, task: Task, token: CancellationToken) {
        let result = self.process(&task, &token).await;
        let id = &task.id;
        let settings = self.settings();
        let final_task = {
            let mut queue = lock(&self.queue);
            let Some(run) = queue.running.remove(id) else {
                return;
            };
            let Some(task) = queue.tasks.iter_mut().find(|task| &task.id == id) else {
                return;
            };
            if let Ok(output) = result {
                task.stage = Stage::Completed;
                task.output = Some(output);
                task.progress = Progress {
                    ratio: Some(1.0),
                    ..Progress::default()
                };
            } else if self.closing.load(Ordering::Acquire) {
                task.stage = Stage::Interrupted;
                task.progress = Progress::default();
            } else if run.intent == Intent::Pause {
                task.stage = Stage::Paused;
            } else if run.intent == Intent::Cancel {
                task.stage = Stage::Cancelled;
                task.progress = Progress::default();
            } else if let Err(error) = result {
                self.log("task", &error.code);
                task.stage = Stage::Failed;
                task.progress = Progress::default();
                task.error = Some(error);
            }
            task.updated = now();
            if let Err(error) = self
                .store
                .save_tasks(std::slice::from_ref(task), settings.history)
            {
                self.log("persistence", &error.code);
            }
            task.clone()
        };
        if matches!(final_task.stage, Stage::Completed | Stage::Cancelled) {
            remove_work(&self.jobs, id);
        }
        self.finished.notify_waiters();
        let _ = self.app.emit("download-finished", &final_task);
        self.emit_state();
        crate::app::system_notification(&self.app, &settings, &final_task);
        self.pump();
    }

    async fn process(&self, task: &Task, token: &CancellationToken) -> Result<Output> {
        let work = self.jobs.join(&task.id);
        tokio::fs::create_dir_all(&work)
            .await
            .map_err(|_| AppError::new("write"))?;
        let settings = self.settings();
        let report = |stage, progress| self.report(&task.id, stage, progress);
        let inputs = if matches!(task.spec.source, Source::Remote { .. })
            || task.spec.options.audio.cover
        {
            let permit = self
                .network
                .enter(|| self.settings().downloads, token)
                .await?;
            let inputs =
                pipeline::fetch(&self.runtime, &task.spec, &work, &settings, token, report).await?;
            drop(permit);
            inputs
        } else {
            pipeline::fetch(&self.runtime, &task.spec, &work, &settings, token, report).await?
        };
        let permit = self.encode.enter(|| self.settings().encodes, token).await?;
        let result = pipeline::convert(
            &self.runtime,
            &task.spec,
            &work,
            &inputs,
            &settings,
            token,
            report,
        )
        .await?;
        self.report(&task.id, Stage::Finalizing, Progress::default());
        let output = pipeline::publish(result, &task.spec, token).await;
        drop(permit);
        output
    }

    fn report(&self, id: &str, stage: Stage, progress: Progress) {
        let record_history = self.settings().history;
        let mut queue = lock(&self.queue);
        let queue = &mut *queue;
        let Some(run) = queue.running.get_mut(id) else {
            return;
        };
        if run.intent != Intent::Run {
            return;
        }
        let Some(task) = queue.tasks.iter_mut().find(|task| task.id == id) else {
            return;
        };
        if !task.stage.can_transition(stage) {
            return;
        }
        let changed = task.stage != stage;
        let note_changed = progress.note.is_some() && task.progress.note != progress.note;
        task.stage = stage;
        task.progress = progress;
        if changed
            && let Err(error) = self
                .store
                .save_tasks(std::slice::from_ref(task), record_history)
        {
            self.log("persistence", &error.code);
        }
        if changed
            || note_changed
            || run
                .last_event
                .is_none_or(|time| time.elapsed() >= Duration::from_millis(230))
        {
            run.last_event = Some(Instant::now());
            let _ = self.app.emit("download-progress", &*task);
        }
    }

    pub async fn shutdown(&self) {
        self.closing.store(true, Ordering::Release);
        self.stop.cancel();
        let _ = tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                let notified = self.finished.notified();
                tokio::pin!(notified);
                notified.as_mut().enable();
                if lock(&self.queue).running.is_empty() {
                    break;
                }
                notified.await;
            }
        })
        .await;
    }

    pub fn log(&self, operation: &str, code: &str) {
        use std::io::Write;
        let _lock = lock(&self.log_lock);
        let path = self.data.join("nextgeny.log");
        if path
            .metadata()
            .is_ok_and(|metadata| metadata.len() > 256 * 1024)
        {
            let previous = self.data.join("nextgeny.previous.log");
            let _ = std::fs::remove_file(&previous);
            let _ = std::fs::rename(&path, previous);
        }
        if let Ok(mut log) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let level = if code == "ok" { "INFO" } else { "WARN" };
            let _ = writeln!(log, "{} {level} {operation} {code}", now());
        }
    }

    pub fn clear_previews(&self) {
        lock(&self.previews).clear();
        lock(&self.media).clear();
    }
}

trait SafeRetry {
    fn options_no_replace(&mut self);
}

impl SafeRetry for Task {
    fn options_no_replace(&mut self) {
        if self.spec.options.conflict == Conflict::Replace {
            self.spec.options.conflict = Conflict::Number;
        }
    }
}

fn remove_work(jobs: &Path, id: &str) {
    if uuid::Uuid::parse_str(id).is_ok() {
        let path = jobs.join(id);
        if std::fs::symlink_metadata(&path)
            .is_ok_and(|metadata| metadata.is_dir() && !metadata.file_type().is_symlink())
        {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}
