// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The index write lane. Analysis and navigation only submit work here.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tcl_lsp_core::workspace_index::{
    DiskIndexSeed,
    persistence::{
        self, CacheLimits, DropGeneration, EncodeEntry, Entry, IdleWrite, IndexCache, Probe,
    },
};
use tower_lsp_server::Client;

const QUIET: Duration = Duration::from_secs(1);
const MAX_DELAY: Duration = Duration::from_secs(20);
const RETRY_POLL: Duration = Duration::from_millis(100);
const BATCH_SIZE: usize = 64;
const BUSY_BATCH_SIZE: usize = 4;
const UNKNOWN_EPOCH: u64 = u64::MAX;
const SHUTDOWN_FILE_LIMIT: usize = 8;
const SHUTDOWN_BUDGET: Duration = Duration::from_millis(750);
const MAINTENANCE_INTERVAL: Duration = Duration::from_secs(300);

/// Activity seen by the native transport and by internal workspace scans.
#[derive(Debug)]
pub struct IndexActivity {
    active: AtomicUsize,
    last: AtomicU64,
    origin: Instant,
}

impl Default for IndexActivity {
    fn default() -> Self {
        Self {
            active: 0.into(),
            last: 0.into(),
            origin: Instant::now(),
        }
    }
}

impl IndexActivity {
    /// Hold off background index writes while this operation is in flight.
    #[must_use]
    pub fn enter(self: &Arc<Self>) -> ActivityGuard {
        self.active.fetch_add(1, Ordering::AcqRel);
        self.touch();
        ActivityGuard(Arc::clone(self))
    }

    fn elapsed_ms(&self) -> u64 {
        u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn touch(&self) {
        self.last.fetch_max(self.elapsed_ms(), Ordering::Release);
    }

    fn can_work(&self) -> bool {
        self.active.load(Ordering::Acquire) == 0
    }

    fn quiet(&self) -> bool {
        self.can_work()
            && Duration::from_millis(
                self.elapsed_ms()
                    .saturating_sub(self.last.load(Ordering::Acquire)),
            ) >= QUIET
    }
}

/// Keeps one foreground operation counted through cancellation or completion.
pub struct ActivityGuard(Arc<IndexActivity>);

impl Drop for ActivityGuard {
    fn drop(&mut self) {
        self.0.touch();
        self.0.active.fetch_sub(1, Ordering::AcqRel);
    }
}

pub(super) struct Target {
    path: PathBuf,
    permission: Arc<AtomicBool>,
    enabled: AtomicBool,
    epoch: AtomicU64,
    replacement_epoch: AtomicU64,
    generation: Mutex<Option<DropGeneration>>,
    source: Option<super::CacheSource>,
}

impl Target {
    pub(super) fn new(path: PathBuf, permission: Arc<AtomicBool>, epoch: Option<u64>) -> Self {
        let generation = DropGeneration::capture_for(&path).ok();
        Self::new_at_generation(path, permission, epoch, generation)
    }

    pub(super) fn new_at_generation(
        path: PathBuf,
        permission: Arc<AtomicBool>,
        epoch: Option<u64>,
        generation: Option<DropGeneration>,
    ) -> Self {
        Self {
            path,
            permission,
            enabled: true.into(),
            epoch: epoch.unwrap_or(UNKNOWN_EPOCH).into(),
            replacement_epoch: UNKNOWN_EPOCH.into(),
            generation: Mutex::new(generation),
            source: None,
        }
    }

    pub(super) fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire) && self.permission.load(Ordering::Acquire)
    }

    pub(super) fn observed_epoch(&self) -> Option<u64> {
        let epoch = self.epoch.load(Ordering::Acquire);
        (epoch != UNKNOWN_EPOCH).then_some(epoch)
    }

    pub(super) fn generation(&self) -> Option<DropGeneration> {
        *self
            .generation
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub(super) fn stop(&self) {
        self.enabled.store(false, Ordering::Release);
    }

    pub(super) fn renewed(&self, permission: Arc<AtomicBool>, generation: DropGeneration) -> Self {
        Self {
            source: self.source.clone(),
            ..Self::new_at_generation(self.path.clone(), permission, None, Some(generation))
        }
    }

    pub(super) fn with_source(mut self, source: super::CacheSource) -> Self {
        self.source = Some(source);
        self
    }

    fn observe_external_epoch(&self, epoch: u64) {
        self.replacement_epoch
            .store(UNKNOWN_EPOCH, Ordering::Release);
        self.epoch.store(epoch, Ordering::Release);
    }

    fn refresh_after_clear(&self) {
        let current = DropGeneration::capture_for(&self.path).ok();
        if let Ok(reader) = persistence::IndexReader::open(&self.path)
            && let Ok(epoch) = reader.epoch()
        {
            self.observe_external_epoch(epoch);
        }
        *self
            .generation
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = current;
    }
}

pub(crate) struct Fact {
    pub(crate) seed: Arc<DiskIndexSeed>,
    pub(crate) text: Arc<str>,
    pub(crate) source_hash: u128,
    pub(crate) context: u128,
    pub(crate) probes: Option<Vec<Probe>>,
}

impl Fact {
    pub(super) fn encode(&self) -> Option<Entry> {
        Entry::encode(
            &self.seed,
            &self.text,
            self.source_hash,
            self.context,
            self.probes.clone()?,
        )
    }
}

pub(super) type Replay = Arc<dyn Fn(&str) -> Option<Pending> + Send + Sync>;

pub(super) enum Pending {
    Ready(Fact, Option<Replay>),
    Encoded(Arc<Entry>, Option<Replay>),
    ReadDisk(Replay),
    VerifyView(super::ViewRefresh, Replay),
    Remove,
}

impl Pending {
    fn prepare(&mut self, key: &str, shutting_down: bool) -> bool {
        // Reuse the result if the transaction hits contention.
        match self {
            Self::ReadDisk(_) | Self::VerifyView(..) if shutting_down => return false,
            Self::ReadDisk(task) => match task(key) {
                Some(Self::Ready(fact, _)) => *self = Self::Ready(fact, Some(Arc::clone(task))),
                Some(pending) => *self = pending,
                None => return false,
            },
            Self::VerifyView(task, replay) => match task.read() {
                Some(fact) => *self = Self::Ready(fact, Some(Arc::clone(replay))),
                None => return false,
            },
            _ => {}
        }
        if let Self::Ready(fact, replay) = self {
            if shutting_down && fact.text.len() > 512 * 1024 {
                return false;
            }
            let Some(entry) = fact.encode() else {
                return false;
            };
            *self = Self::Encoded(Arc::new(entry), replay.take());
        }
        true
    }
}

pub(super) struct Job {
    pub(super) target: Arc<Target>,
    pub(super) rows: BTreeMap<String, Pending>,
    pub(super) inventory: Option<BTreeSet<String>>,
    pub(super) replace: bool,
    pub(super) context: Option<(u128, String)>,
    pub(super) report: Option<super::ScanReport>,
    artifacts: BTreeMap<u128, ScheduledArtifact>,
    pub(super) used: bool,
    pub(super) rebuild_ms: u64,
    saved_artifacts: usize,
    db: Option<Arc<IndexCache>>,
    epoch: u64,
    generation: Option<DropGeneration>,
    advanced_epoch: bool,
    queued_at: Instant,
    retry_at: Instant,
    failures: u32,
}

struct ScheduledArtifact {
    pending: PendingArtifact,
    enqueued: Instant,
}

fn shared_artifact(key: u128) -> bool {
    matches!(
        key,
        super::discovery::KEY | super::evidence::KEY | persistence::ITEM_TREES
    )
}

pub(super) enum PendingArtifact {
    Deferred(Box<dyn FnOnce() -> Option<Vec<u8>> + Send>),
    Updates {
        base: Option<Vec<u8>>,
        pending: VecDeque<ArtifactUpdate>,
        group: u128,
    },
    Encoded(Option<Vec<u8>>),
}

type ArtifactUpdate = Box<dyn FnOnce(Option<&[u8]>) -> Option<Vec<u8>> + Send>;

impl PendingArtifact {
    pub(super) fn update(group: u128, edit: ArtifactUpdate) -> Self {
        Self::Updates {
            base: None,
            pending: VecDeque::from([edit]),
            group,
        }
    }

    fn merge(&mut self, newer: Self) {
        let Self::Updates {
            base,
            mut pending,
            group,
        } = newer
        else {
            *self = newer;
            return;
        };
        match self {
            Self::Updates {
                pending: old,
                group: old_group,
                ..
            } if *old_group == group => {
                old.append(&mut pending);
                while old.len() > 4 {
                    old.pop_front();
                }
            }
            Self::Encoded(bytes) => {
                *self = Self::Updates {
                    base: bytes.take().or(base),
                    pending,
                    group,
                };
            }
            Self::Deferred(_) | Self::Updates { .. } => {
                *self = Self::Updates {
                    base,
                    pending,
                    group,
                }
            }
        }
    }

    fn encoded(&mut self) -> Option<&[u8]> {
        if !matches!(self, Self::Encoded(_)) {
            let prepared = match std::mem::replace(self, Self::Encoded(None)) {
                Self::Deferred(encode) => encode(),
                Self::Updates {
                    mut base, pending, ..
                } => {
                    for update in pending {
                        if let Some(newer) = update(base.as_deref()) {
                            base = Some(newer);
                        }
                    }
                    base
                }
                Self::Encoded(_) => unreachable!("checked above"),
            };
            *self = Self::Encoded(prepared);
        }
        match self {
            Self::Encoded(bytes) => bytes.as_deref(),
            _ => unreachable!("artifact already encoded"),
        }
    }
}

impl Job {
    pub(super) fn insert_artifact(&mut self, key: u128, pending: PendingArtifact) {
        self.add_artifact(
            key,
            ScheduledArtifact {
                pending,
                enqueued: Instant::now(),
            },
        );
    }

    fn add_artifact(&mut self, key: u128, artifact: ScheduledArtifact) {
        match self.artifacts.entry(key) {
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                let existing = entry.get_mut();
                existing.pending.merge(artifact.pending);
                existing.enqueued = existing.enqueued.max(artifact.enqueued);
            }
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(artifact);
            }
        }
        if self.artifacts.len() > 64
            && let Some(key) = self.oldest_artifact(|key| !shared_artifact(key))
        {
            self.artifacts.remove(&key);
        }
    }

    fn oldest_artifact(&self, eligible: impl Fn(u128) -> bool) -> Option<u128> {
        self.artifacts
            .iter()
            .filter(|(key, _)| eligible(**key))
            .min_by_key(|(_, artifact)| artifact.enqueued)
            .map(|(key, _)| *key)
    }

    pub(super) fn new(target: Arc<Target>) -> Self {
        let epoch = target.observed_epoch();
        Self::new_at_epoch(target, epoch)
    }

    pub(super) fn new_at_epoch(target: Arc<Target>, epoch: Option<u64>) -> Self {
        let generation = target.generation();
        Self::new_at_generation(target, epoch, generation)
    }

    pub(super) fn new_at_generation(
        target: Arc<Target>,
        epoch: Option<u64>,
        generation: Option<DropGeneration>,
    ) -> Self {
        let now = Instant::now();
        Self {
            epoch: epoch.unwrap_or(UNKNOWN_EPOCH),
            generation,
            target,
            rows: BTreeMap::new(),
            inventory: None,
            replace: false,
            context: None,
            report: None,
            artifacts: BTreeMap::new(),
            used: false,
            rebuild_ms: 0,
            saved_artifacts: 0,
            db: None,
            advanced_epoch: false,
            queued_at: now,
            retry_at: now,
            failures: 0,
        }
    }

    fn has_work(&self) -> bool {
        self.has_writes() || self.used
    }

    fn has_writes(&self) -> bool {
        !self.rows.is_empty()
            || self.inventory.is_some()
            || self.context.is_some()
            || self.replace
            || !self.artifacts.is_empty()
    }

    fn open_db(&self) -> Result<Arc<IndexCache>, String> {
        if let Some(db) = &self.db {
            return Ok(Arc::clone(db));
        }
        let producer = self
            .target
            .source
            .as_ref()
            .map(super::CacheSource::producer);
        IndexCache::open_recovering_with_producer(
            &self.target.path,
            Some(producer.as_ref().unwrap_or_else(|| super::index_producer())),
        )
        .map(|(db, _)| Arc::new(db))
        .map_err(|error| error.to_string())
    }

    fn same_database(&self, other: &Self) -> bool {
        self.target.path == other.target.path
            && Arc::ptr_eq(&self.target.permission, &other.target.permission)
    }

    fn follow_local_rebuild(&mut self) {
        let replacement = self.target.replacement_epoch.load(Ordering::Acquire);
        if replacement != UNKNOWN_EPOCH && self.epoch.checked_add(1) == Some(replacement) {
            self.epoch = replacement;
        }
    }

    fn merge(&mut self, newer: Self) {
        if self.generation != newer.generation
            || (self.epoch != UNKNOWN_EPOCH
                && newer.epoch != UNKNOWN_EPOCH
                && self.epoch != newer.epoch)
        {
            if newer.queued_at >= self.queued_at {
                *self = newer;
            }
            return;
        }
        if self.epoch == UNKNOWN_EPOCH {
            self.epoch = newer.epoch;
        }
        if self.target.source.is_none() && newer.target.source.is_some() {
            self.target = Arc::clone(&newer.target);
        }
        if newer.inventory.is_some() {
            self.inventory = newer.inventory;
        } else if let Some(inventory) = &mut self.inventory {
            for (key, pending) in &newer.rows {
                if matches!(pending, Pending::Remove) {
                    inventory.remove(key);
                } else {
                    inventory.insert(key.clone());
                }
            }
        }
        self.rows.extend(newer.rows);
        self.used |= newer.used;
        self.rebuild_ms = self.rebuild_ms.max(newer.rebuild_ms);
        for (key, artifact) in newer.artifacts {
            self.add_artifact(key, artifact);
        }
        if newer.context.is_some() {
            self.context = newer.context;
        }
        if newer.report.is_some() {
            self.report = newer.report;
        }
        self.replace |= newer.replace;
    }
}

#[derive(Default)]
struct Queue {
    active: bool,
    jobs: VecDeque<Job>,
    limits: CacheLimits,
    last_uses: BTreeMap<PathBuf, Instant>,
}

#[derive(Clone, Default)]
pub(super) struct Writer {
    pub(super) activity: Arc<IndexActivity>,
    queue: Arc<Mutex<Queue>>,
    lane: Arc<tokio::sync::Mutex<()>>,
    shutdown: Arc<AtomicBool>,
    last_maintenance: Arc<Mutex<Option<Instant>>>,
}

enum Step {
    Progress,
    Interrupted,
    Superseded,
    Retry(String),
}

impl Writer {
    pub(super) fn limits(&self) -> CacheLimits {
        self.queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .limits
    }

    pub(super) fn set_limits(&self, limits: CacheLimits) {
        let mut queue = self
            .queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if queue.limits == limits {
            return;
        }
        queue.limits = limits;
        let mut remaining = limits.max_pending_rows;
        for job in &mut queue.jobs {
            remaining = remaining.saturating_sub(defer_rows(&mut job.rows, remaining));
        }
        drop(queue);
        *self
            .last_maintenance
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    pub(super) fn enqueue(&self, mut job: Job, client: &Client) {
        if self.shutdown.load(Ordering::Acquire) || !job.target.enabled() {
            return;
        }
        let mut queue = self
            .queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        job.follow_local_rebuild();
        queue.jobs.retain(|pending| pending.target.enabled());
        if job.used {
            let now = Instant::now();
            queue
                .last_uses
                .retain(|_, used| now.duration_since(*used) < MAINTENANCE_INTERVAL);
            if queue.last_uses.contains_key(&job.target.path) {
                job.used = false;
            } else {
                queue.last_uses.insert(job.target.path.clone(), now);
            }
        }
        if !job.has_work() {
            return;
        }
        let max_pending = queue.limits.max_pending_rows;
        if let Some(position) = queue.jobs.iter().position(|old| old.same_database(&job)) {
            let other_rows = queue
                .jobs
                .iter()
                .enumerate()
                .filter(|(index, _)| *index != position)
                .map(|(_, pending)| pending.rows.values().filter(|row| row.is_dense()).count())
                .sum::<usize>();
            let previous = &mut queue.jobs[position];
            previous.merge(job);
            defer_rows(&mut previous.rows, max_pending.saturating_sub(other_rows));
        } else {
            let queued = dense_count(&queue.jobs);
            defer_rows(&mut job.rows, max_pending.saturating_sub(queued));
            queue.jobs.push_back(job);
        }
        if !queue.active {
            queue.active = true;
            let writer = self.clone();
            let client = client.clone();
            crate::rt::spawn(async move { writer.run(client).await });
        }
    }

    pub(super) async fn exclusive(&self) -> tokio::sync::OwnedMutexGuard<()> {
        Arc::clone(&self.lane).lock_owned().await
    }

    pub(super) fn discard_revoked(&self) {
        self.queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .jobs
            .retain(|job| job.target.enabled());
    }

    async fn run(self, client: Client) {
        loop {
            let lane = self.exclusive().await;
            if self.shutdown.load(Ordering::Acquire) {
                return;
            }
            let job = {
                let mut queue = self
                    .queue
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                queue.jobs.retain(|job| job.target.enabled());
                if queue.jobs.is_empty() {
                    queue.active = false;
                    return;
                }
                let allowed = |job: &Job| {
                    job.retry_at <= Instant::now()
                        && (self.activity.quiet()
                            || (job.queued_at.elapsed() >= MAX_DELAY && self.activity.can_work()))
                };
                queue
                    .jobs
                    .iter()
                    .position(allowed)
                    .and_then(|i| queue.jobs.remove(i))
            };
            let Some(job) = job else {
                drop(lane);
                crate::rt::sleep(RETRY_POLL).await;
                continue;
            };
            self.process(job, lane, None, &client).await;
            crate::rt::sleep(RETRY_POLL).await;
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "keeps the writer lane and retry transitions together"
    )]
    async fn process(
        &self,
        mut job: Job,
        lane: tokio::sync::OwnedMutexGuard<()>,
        deadline: Option<Instant>,
        client: &Client,
    ) {
        let activity = Arc::clone(&self.activity);
        let limit = if deadline.is_some() {
            SHUTDOWN_FILE_LIMIT
        } else if activity.quiet() {
            BATCH_SIZE
        } else {
            BUSY_BATCH_SIZE
        };
        let maintenance = Arc::clone(&self.last_maintenance);
        let queue = Arc::clone(&self.queue);
        let shutdown = Arc::clone(&self.shutdown);
        let limits = self.limits();
        let Ok((mut job, result, lane)) = crate::rt::spawn_blocking(move || {
            let allowed = || {
                deadline.map_or_else(
                    || !shutdown.load(Ordering::Acquire) && activity.can_work(),
                    |end| Instant::now() < end,
                )
            };
            let result = run_batch(&mut job, &allowed, limit, deadline.is_some());
            if !job.has_writes() {
                job.db = None;
                let used = std::mem::take(&mut job.used);
                if matches!(result, Step::Progress)
                    && (used || job.rebuild_ms != 0)
                    && deadline.is_none()
                    && allowed()
                    && let Ok(reader) = persistence::IndexReader::open(&job.target.path)
                {
                    let _ = reader.record_activity(used, job.rebuild_ms);
                }
            }
            let maintenance_allowed = || {
                !shutdown.load(Ordering::Acquire)
                    && activity.quiet()
                    && queue
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .jobs
                        .is_empty()
            };
            if deadline.is_none()
                && matches!(result, Step::Progress)
                && !job.has_work()
                && job.target.enabled()
                && maintenance_allowed()
                && claim_maintenance(&maintenance)
            {
                persistence::maintain_while_idle(&job.target.path, limits, maintenance_allowed);
                persistence::sweep_while_idle(&job.target.path, maintenance_allowed);
            }
            (job, result, lane)
        })
        .await
        else {
            return;
        };
        if std::mem::take(&mut job.advanced_epoch) {
            let mut queue = self
                .queue
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for pending in &mut queue.jobs {
                if Arc::ptr_eq(&pending.target, &job.target) {
                    // This rebuild only replaces saved facts from the previous
                    // scan. Edits queued against its live generation still apply.
                    pending.follow_local_rebuild();
                }
            }
        }
        let mut message = None;
        match result {
            Step::Progress if !job.has_work() => {
                if let Some(report) = job.report.take() {
                    message = Some(report.finish());
                } else if let Some(super::CacheSource::Artifact {
                    namespace, file, ..
                }) = &job.target.source
                    && job.saved_artifacts != 0
                {
                    message = Some(format!(
                        "index: {namespace} saved={} ({})",
                        job.saved_artifacts,
                        file.display()
                    ));
                }
            }
            Step::Superseded => {}
            outcome => {
                if let Step::Retry(error) = outcome {
                    job.failures = job.failures.saturating_add(1);
                    job.retry_at = Instant::now()
                        + Duration::from_millis(100 * (1_u64 << job.failures.min(8)));
                    if job.failures == 1 {
                        message = Some(format!("index: idle write deferred ({error})"));
                    }
                }
                if job.has_work() && job.target.enabled() {
                    self.requeue(job);
                }
            }
        }
        drop(lane);
        if let Some(message) = message {
            client.log_message(crate::MessageType::LOG, message).await;
        }
    }

    fn requeue(&self, mut job: Job) {
        let mut queue = self
            .queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Edits queued during the batch take priority by key.
        if let Some(position) = queue.jobs.iter().position(|new| new.same_database(&job)) {
            let newer = queue.jobs.remove(position).expect("queued index write");
            job.merge(newer);
        }
        let queued = dense_count(&queue.jobs);
        defer_rows(
            &mut job.rows,
            queue.limits.max_pending_rows.saturating_sub(queued),
        );
        queue.jobs.push_back(job);
    }

    pub(super) async fn flush_ready(&self, client: &Client) {
        self.shutdown.store(true, Ordering::Release);
        let deadline = Instant::now() + SHUTDOWN_BUDGET;
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let Ok(lane) = crate::rt::timeout(remaining, self.exclusive()).await else {
                return;
            };
            let job = self
                .queue
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .jobs
                .pop_front();
            let Some(job) = job else { return };
            if job.retry_at <= Instant::now() {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if crate::rt::timeout(remaining, self.process(job, lane, Some(deadline), client))
                    .await
                    .is_err()
                {
                    return;
                }
            }
        }
    }
}

impl Pending {
    fn is_dense(&self) -> bool {
        matches!(
            self,
            Self::Ready(..) | Self::Encoded(..) | Self::VerifyView(..)
        )
    }
}

fn dense_count(jobs: &VecDeque<Job>) -> usize {
    jobs.iter()
        .flat_map(|job| job.rows.values())
        .filter(|row| row.is_dense())
        .count()
}

fn defer_rows(rows: &mut BTreeMap<String, Pending>, capacity: usize) -> usize {
    let mut dense = 0;
    for row in rows.values_mut().filter(|row| row.is_dense()) {
        if dense >= capacity {
            let replay = match row {
                Pending::Ready(_, replay) | Pending::Encoded(_, replay) => replay.take(),
                Pending::VerifyView(_, replay) => Some(Arc::clone(replay)),
                _ => None,
            };
            if let Some(replay) = replay {
                *row = Pending::ReadDisk(replay);
                continue;
            }
        }
        dense += 1;
    }
    dense
}

fn claim_maintenance(last: &Mutex<Option<Instant>>) -> bool {
    let mut last = last
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if last.is_some_and(|previous| previous.elapsed() < MAINTENANCE_INTERVAL) {
        return false;
    }
    *last = Some(Instant::now());
    true
}

#[expect(
    clippy::too_many_lines,
    reason = "keeps the drop epoch and transaction bookkeeping together"
)]
fn run_batch(job: &mut Job, idle: &impl Fn() -> bool, limit: usize, shutting_down: bool) -> Step {
    let target = Arc::clone(&job.target);
    let allowed = || idle() && target.enabled();
    if !allowed() {
        return Step::Interrupted;
    }
    let library_root = match &target.source {
        Some(super::CacheSource::Library(root)) if !shutting_down => Some(root),
        _ => None,
    };
    if shutting_down {
        job.artifacts
            .retain(|_, artifact| matches!(artifact.pending, PendingArtifact::Encoded(_)));
    }
    if !job.has_writes() && library_root.is_none() {
        return Step::Progress;
    }
    let _fence = match job.generation.map_or(Ok(None), |generation| {
        generation.begin_write_for(&target.path)
    }) {
        Ok(Some(fence)) => fence,
        Ok(None) => {
            target.refresh_after_clear();
            return Step::Superseded;
        }
        Err(error) => return Step::Retry(error.to_string()),
    };
    let db = match job.open_db() {
        Ok(db) => db,
        Err(error) => return Step::Retry(error),
    };
    if job.epoch != UNKNOWN_EPOCH && job.epoch != db.epoch() {
        job.target.observe_external_epoch(db.epoch());
        return Step::Superseded;
    }
    let expected = db.epoch();
    job.epoch = expected;
    job.target.epoch.store(expected, Ordering::Release);
    job.db = Some(Arc::clone(&db));

    if job.rows.is_empty()
        && job.inventory.is_none()
        && job.context.is_none()
        && !job.replace
        && !job.artifacts.is_empty()
    {
        return write_artifact(job, &db, allowed);
    }

    let mut entries = BTreeMap::new();
    let mut removed = BTreeSet::new();
    let mut completed = Vec::new();
    // Start rebuilds with a small epoch change, followed by ordinary chunks.
    if !job.replace {
        for (key, pending) in job.rows.iter_mut().take(limit) {
            if !allowed() {
                break;
            }
            completed.push(key.clone());
            if !pending.prepare(key, shutting_down) {
                continue;
            }
            match pending {
                Pending::Encoded(entry, _) => {
                    entries.insert(key.clone(), Arc::clone(entry));
                }
                Pending::Remove => {
                    removed.insert(key.clone());
                }
                Pending::Ready(..) | Pending::ReadDisk(_) | Pending::VerifyView(..) => {
                    unreachable!("pending refresh was already handled")
                }
            }
        }
    }
    let last = completed.len() == job.rows.len();
    if last && let Some(root) = library_root {
        match db.missing_library_rows(root, allowed) {
            Ok(missing) => {
                entries.retain(|key, _| !missing.contains(key));
                removed.extend(missing);
            }
            Err(_) if !allowed() => return Step::Interrupted,
            Err(error) => return Step::Retry(error.to_string()),
        }
    }
    if !job.has_writes() && removed.is_empty() {
        return Step::Progress;
    }
    let options = IdleWrite {
        replace: job.replace,
        inventory: last.then_some(job.inventory.as_ref()).flatten(),
        removed: Some(&removed),
        context: job
            .context
            .as_ref()
            .map(|(key, value)| (*key, value.as_str())),
    };
    match db.try_write_idle(&entries, options, allowed) {
        Ok(true) => {
            if let Some(report) = &mut job.report {
                report.saved += entries.len();
            }
            job.epoch = db.epoch();
            job.advanced_epoch = job.replace;
            if job.replace {
                job.target
                    .replacement_epoch
                    .store(job.epoch, Ordering::Release);
            }
            job.target.epoch.store(job.epoch, Ordering::Release);
            for key in completed {
                job.rows.remove(&key);
            }
            if last {
                job.inventory = None;
            }
            job.context = None;
            job.replace = false;
            job.failures = 0;
            Step::Progress
        }
        Ok(false) if !allowed() => Step::Interrupted,
        Ok(false) => match db.latest_epoch() {
            Ok(epoch) if epoch != expected => {
                job.target.observe_external_epoch(epoch);
                Step::Superseded
            }
            _ => Step::Retry("index database changed".to_owned()),
        },
        Err(error) => {
            job.db = None;
            Step::Retry(error.to_string())
        }
    }
}

fn write_artifact(job: &mut Job, db: &IndexCache, allowed: impl Fn() -> bool) -> Step {
    let Some(key) = job
        .oldest_artifact(shared_artifact)
        .or_else(|| job.oldest_artifact(|_| true))
    else {
        return Step::Progress;
    };
    let Some(payload) = job
        .artifacts
        .get_mut(&key)
        .and_then(|artifact| artifact.pending.encoded())
    else {
        job.artifacts.remove(&key);
        return Step::Progress;
    };
    let written = if shared_artifact(key) {
        db.try_write_shared_artifact(key, payload, &allowed)
    } else {
        db.try_write_artifact(key, payload, &allowed)
    };
    match written {
        Ok(true) => {
            job.artifacts.remove(&key);
            job.saved_artifacts += 1;
            job.failures = 0;
            Step::Progress
        }
        Ok(false) if !allowed() => Step::Interrupted,
        Ok(false) => {
            if let Ok(epoch) = db.latest_epoch()
                && epoch != job.epoch
            {
                job.target.observe_external_epoch(epoch);
                return Step::Superseded;
            }
            Step::Retry("index database changed".to_owned())
        }
        Err(error) => {
            job.db = None;
            Step::Retry(error.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artifact_queue_prefers_shared_and_newer_work_under_pressure() {
        let target = Arc::new(Target::new(
            PathBuf::from("index.redb"),
            Arc::new(AtomicBool::new(true)),
            None,
        ));
        let mut job = Job::new(target);
        let now = Instant::now();
        let shared = super::super::discovery::KEY;
        let record = |order| ScheduledArtifact {
            pending: PendingArtifact::Encoded(Some(vec![0])),
            enqueued: now + Duration::from_secs(order),
        };
        job.add_artifact(shared, record(0));
        for (ordinal, key) in (1..=64).rev().enumerate() {
            job.add_artifact(key, record(ordinal as u64 + 1));
        }
        assert!(job.artifacts.contains_key(&shared));
        assert!(job.artifacts.contains_key(&1));
        assert!(!job.artifacts.contains_key(&64));
        assert_eq!(job.artifacts.len(), 64);
    }

    #[test]
    fn artifact_updates_preserve_variants_of_one_source_revision() {
        let append = |group, byte| {
            PendingArtifact::update(
                group,
                Box::new(move |base| {
                    let mut patched = base.unwrap_or_default().to_vec();
                    patched.push(byte);
                    Some(patched)
                }),
            )
        };
        let mut pending = append(1, b'a');
        pending.merge(append(1, b'b'));
        pending.merge(PendingArtifact::update(1, Box::new(|_| None)));
        assert_eq!(pending.encoded(), Some(b"ab".as_slice()));
        pending.merge(append(1, b'c'));
        assert_eq!(pending.encoded(), Some(b"abc".as_slice()));

        let mut pending = append(1, b'a');
        pending.merge(append(2, b'b'));
        assert_eq!(pending.encoded(), Some(b"b".as_slice()));
    }

    #[test]
    fn shutdown_skips_unprepared_artifacts_without_opening_a_database() {
        let target = Arc::new(Target::new(
            PathBuf::from("unused-index.redb"),
            Arc::new(AtomicBool::new(true)),
            None,
        ));
        let mut job = Job::new(target);
        job.insert_artifact(
            1,
            PendingArtifact::Deferred(Box::new(|| panic!("started optional work at shutdown"))),
        );

        assert!(matches!(
            run_batch(&mut job, &|| true, 1, true),
            Step::Progress
        ));
        assert!(!job.has_work());
        assert!(job.db.is_none());
    }

    #[test]
    fn a_clear_fences_queued_rows_and_allows_later_writes() {
        let directory = std::env::temp_dir().join(format!(
            "tcl-idle-writer-epoch-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        let path = directory.join("workspace.redb");
        let cache = IndexCache::open(&path).unwrap();
        let target = Arc::new(Target::new(
            path.clone(),
            Arc::new(AtomicBool::new(true)),
            Some(cache.epoch()),
        ));
        let mut queued = Job::new(Arc::clone(&target));
        queued.context = Some((1, "{}".to_owned()));
        persistence::drop_database(&path).unwrap();

        assert!(matches!(
            run_batch(&mut queued, &|| true, 1, false),
            Step::Superseded
        ));
        let mut later = Job::new(target);
        later.context = Some((2, "{}".to_owned()));
        assert!(matches!(
            run_batch(&mut later, &|| true, 1, false),
            Step::Progress
        ));
        let saved = persistence::inspect(&path, false).unwrap();
        assert!(saved["contexts"].get(format!("{:032x}", 1)).is_none());
        assert!(saved["contexts"].get(format!("{:032x}", 2)).is_some());
        drop((cache, later));
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn writes_during_a_scan_refill_update_its_inventory() {
        let target = Arc::new(Target::new(
            PathBuf::from("index.redb"),
            Arc::new(AtomicBool::new(true)),
            Some(1),
        ));
        let mut scan = Job::new(Arc::clone(&target));
        scan.inventory = Some(BTreeSet::from(["old".to_owned()]));
        let mut delta = Job::new(Arc::clone(&target));
        delta.rows.insert("old".to_owned(), Pending::Remove);
        delta.rows.insert(
            "new".to_owned(),
            Pending::Ready(
                Fact {
                    seed: Arc::new(DiskIndexSeed::from_analysis(
                        "new",
                        tcl_compiler::analyser::Analyser::new()
                            .analyse_for_workspace_index("", "tcl8.6"),
                    )),
                    text: "".into(),
                    source_hash: 0,
                    context: 0,
                    probes: Some(Vec::new()),
                },
                None,
            ),
        );
        scan.merge(delta);
        assert_eq!(scan.inventory, Some(BTreeSet::from(["new".to_owned()])));
    }
}
