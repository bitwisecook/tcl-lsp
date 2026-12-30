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

//! Per-dialect [`CommandRegistry`] cache.
//!
//! Each canonical dialect gets one lazily-built, cached registry so the
//! per-call build cost is paid once. Unparseable dialect strings collapse to
//! the plain-Tcl entry so a stream of typos cannot leak one registry per typo.
//!
//! Entries are held as [`Arc<CommandRegistry>`] and handed out as handles.
//! The **profile axis** is a closed set (the dialect catalogue), so those
//! entries live for the process either way and [`registry_for_profile`] still
//! offers them as `&'static`. The **overlay axis** is bounded by user edits
//! instead, so those generations are refcounted: when a superseded one is
//! dropped from the table and the last analysis holding it finishes, its
//! memory is actually returned. See the memory note on
//! [`registry_for_profile_with_overlay`].
//!
//! Lives in `tcl-registry` (not a consumer crate) so every downstream
//! tool — the CLI, the compiler explorer, future MCP/AI surfaces — shares
//! one cache rather than each rebuilding its own.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};

use rustc_hash::FxHashMap;
use tcl_dialect::DialectProfile;
use tcl_dialect::model::{Family, SpecProvider};

use crate::registry::CommandRegistry;
use crate::spec::CommandSpec;

/// The `(profile, overlay)` lookup table's own type, named so the static, the
/// sweep, and its test all say the same thing.
type RegistryTable = FxHashMap<(&'static str, u64), Arc<CommandRegistry>>;

/// Every `(profile, overlay)` registry built so far.
///
static REGISTRIES: OnceLock<Mutex<RegistryTable>> = OnceLock::new();

type OverlayBuilder = Arc<dyn Fn(&'static DialectProfile) -> Arc<CommandRegistry> + Send + Sync>;
const OVERLAY_BUILDER_LIMIT: usize = 4;
static OVERLAY_BUILDERS: Mutex<Vec<(u64, OverlayBuilder)>> = Mutex::new(Vec::new());

/// Register a content-addressed overlay for lazy assembly. Keep recent
/// builders so in-flight queries using the previous configuration can finish.
pub fn register_overlay_builder(
    overlay: u64,
    build: impl Fn(&'static DialectProfile) -> Arc<CommandRegistry> + Send + Sync + 'static,
) {
    if overlay == 0 {
        return;
    }
    let mut builders = OVERLAY_BUILDERS.lock().expect("overlay builder mutex");
    let builder = builders
        .iter()
        .position(|(key, _)| *key == overlay)
        .map_or_else(
            || Arc::new(build) as OverlayBuilder,
            |index| builders.remove(index).1,
        );
    builders.push((overlay, builder));
    if builders.len() > OVERLAY_BUILDER_LIMIT {
        builders.remove(0);
    }
    OVERLAY_EPOCH.fetch_add(1, Ordering::AcqRel);
}

/// How many times the overlaid generations the table indexes have changed:
/// one for each overlay generation installed and one for each sweep that
/// retires any. See [`overlay_epoch`].
static OVERLAY_EPOCH: AtomicU64 = AtomicU64::new(0);

/// A number that moves whenever an overlay generation is installed in, or
/// retired from, the `(profile, overlay)` table.
///
/// The table is process-wide, unsynchronised state a memoised store cannot see
/// change: a query that found no generation for an overlay has no input to
/// tell it one has been installed since. A host that keeps such a store takes
/// this as one of its inputs — the way the language server's database takes the
/// evaluator epoch — and moves it when it installs the packs an overlay names,
/// so what was memoised against the old answer is asked again. Un-overlaid
/// entries are a closed set that are built lazily and never retired, and do not
/// move it.
#[must_use]
pub fn overlay_epoch() -> u64 {
    OVERLAY_EPOCH.load(Ordering::Acquire)
}

/// The process-wide **plain default** registry — exactly what
/// [`CommandRegistry::build_default`] produces, built once.
///
/// For callers that genuinely need no dialect layering and reached for
/// `build_default()` to say so.  `build_default()` is a *constructor*, not an
/// accessor: it rebuilds several hundred `CommandSpec`s on
/// every call.  Hot paths that run per CFG build — so, per keystroke — were
/// calling it directly; they want this.
///
/// Deliberately *not* routed through [`registry_for_profile`]: that would
/// attach the `PLAIN_TCL` profile and its (currently empty) base layers, which
/// is a behavioural claim this accessor does not need to make.  Same
/// constructor, same bytes, once.
pub fn default_registry() -> &'static CommandRegistry {
    static DEFAULT: OnceLock<CommandRegistry> = OnceLock::new();
    DEFAULT.get_or_init(CommandRegistry::build_default)
}

/// The un-overlaid registry for `profile` as a **handle**, building it on
/// first use.
///
/// Same entry [`registry_for_profile`] returns — overlay `0` — just shared as
/// an [`Arc`] rather than as a `&'static`. Callers whose registry may be
/// either a plain profile registry or a pack-carrying overlay want this, so
/// both arms of that choice have one type; holding the handle is also what
/// keeps an overlay generation alive for the length of an analysis.
///
/// The profile axis is a closed set and [`prune_overlays`] retains every
/// overlay-`0` entry unconditionally, so these particular handles are never
/// retired: the table's own reference outlives the process.
#[must_use]
pub(crate) fn registry_handle_for_profile(
    profile: &'static DialectProfile,
) -> Arc<CommandRegistry> {
    registry_for_profile_with_overlay(profile, 0, |_| {})
}

/// Every profile whose handle has been promoted to a `&'static` view.
///
/// Backs [`registry_for_profile`]. The value is a leaked *clone of the
/// handle*, not a second registry, so the `&'static` and the `Arc` name one
/// allocation and cannot drift apart.
static LEAKED: OnceLock<Mutex<FxHashMap<&'static str, &'static CommandRegistry>>> = OnceLock::new();

/// Return the cached registry for `profile`, building it on first use.
///
/// The registry is the default build plus the profile's
/// [`base_layers`](DialectProfile::base_layers) command packs, keyed by the
/// profile's canonical name — so aliases share their canonical entry and
/// every unknown dialect string shares the one `PLAIN_TCL` entry.
///
/// The `&'static` is honest here and stays: the dialect catalogue is closed,
/// these entries are pinned by the table for the process lifetime, and several
/// hundred call sites across the tree are correctly process-lifetime. The
/// promotion leaks a clone of the profile's handle — one `Arc` per profile,
/// eight bytes each — rather than a copy of the registry.
#[must_use]
pub(crate) fn registry_for_profile(profile: &'static DialectProfile) -> &'static CommandRegistry {
    let leaked = LEAKED.get_or_init(|| Mutex::new(FxHashMap::default()));
    if let Some(view) = leaked
        .lock()
        .expect("registry leak map mutex")
        .get(profile.name)
        .copied()
    {
        return view;
    }
    // Built outside the lock: the miss path runs `build_default` plus the
    // profile's layers, and nothing about that needs this map held.
    let handle = registry_handle_for_profile(profile);
    let mut guard = leaked.lock().expect("registry leak map mutex");
    if let Some(view) = guard.get(profile.name).copied() {
        // Another thread promoted this profile while we were building. Its
        // handle and ours are clones of one cache entry, so either view is
        // the same allocation; keep the one already published and let ours
        // drop.
        return view;
    }
    let pinned: &'static Arc<CommandRegistry> = Box::leak(Box::new(handle));
    let view: &'static CommandRegistry = pinned.as_ref();
    guard.insert(profile.name, view);
    view
}

/// The `(profile, overlay)` registry if built or registered for lazy assembly.
///
/// The overlay's *contents* come from a closure only its owner can write —
/// `tcl-spectcl`, which parses the packs — so a consumer that knows only the
/// overlay's identity (a `u64` handed to it as configuration, e.g. through a
/// salsa input) cannot ask for it with [`registry_for_profile_with_overlay`]:
/// on a miss it would build and permanently cache a *pack-less* registry under
/// the pack's key.
///
/// A consumer passes the key it was given and answers a `None` for itself:
/// the miss means there is no installed registry or builder for that overlay.
/// The analyser, which only
/// advises and runs again once they are, reads [`registry_for_profile`]
/// meanwhile; anything that compiles reports the miss
/// ([`crate::model::OverlayMiss`]) and does not go on without the packs.
///
/// It exists because the **analyser** needs it. Because the EDA vendor libraries
/// are bundled loadables (`docs/design/registry/spec-packs.md`), "which commands
/// exist" is not answerable from compiled-in data alone, and the
/// analyser — which resolves its own registry from its `DialectProfile` — has
/// to be able to reach the pack-carrying entry without depending on the
/// loader crate that sits above it.
#[must_use]
pub(crate) fn registry_for_profile_if_built(
    profile: &'static DialectProfile,
    overlay: u64,
) -> Option<Arc<CommandRegistry>> {
    if overlay == 0 {
        return Some(registry_handle_for_profile(profile));
    }
    let map = REGISTRIES.get_or_init(|| Mutex::new(FxHashMap::default()));
    if let Some(registry) = map
        .lock()
        .expect("registry cache mutex")
        .get(&(profile.name, overlay))
    {
        return Some(Arc::clone(registry));
    }
    if let Some(imported) = imported_commands(overlay) {
        return imported.registry(profile, overlay);
    }
    let builder = OVERLAY_BUILDERS
        .lock()
        .expect("overlay builder mutex")
        .iter()
        .find(|(key, _)| *key == overlay)
        .map(|(_, builder)| Arc::clone(builder))?;
    // Builders may resolve the plain context and enter the registry table.
    Some(builder(profile))
}

/// The commands an overlay adds under names other files import, over the
/// overlay `base`.
#[derive(Clone)]
struct ImportedCommands {
    base: u64,
    /// `(bare name, imported command)`, sorted.
    names: Arc<[(String, String)]>,
}

/// Every overlay [`overlay_with_imports`] has named. An entry is a few names,
/// and only an edit of an import statement in a loaded file makes a new one,
/// so none is dropped.
static IMPORTED: OnceLock<Mutex<FxHashMap<u64, ImportedCommands>>> = OnceLock::new();

fn imported_commands(overlay: u64) -> Option<ImportedCommands> {
    let table = IMPORTED.get()?.lock().expect("imported commands mutex");
    table.get(&overlay).cloned()
}

/// The overlay `base` with commands under the names that the files a document
/// loads import: `test` for `tcltest::test`, when the document sources a
/// helper that runs `namespace import ::tcltest::*`. `names` holds
/// `(bare name, command)` pairs.
///
/// The key is a hash of its content, so it is the same in every process and
/// for every document that loads the same imports.
#[must_use]
pub fn overlay_with_imports(base: u64, names: &[(String, String)]) -> u64 {
    if names.is_empty() {
        return base;
    }
    let mut names = names.to_vec();
    names.sort_unstable();
    names.dedup();
    let mut hasher = rustc_hash::FxHasher::default();
    std::hash::Hash::hash(&(base, &names), &mut hasher);
    let key = std::hash::Hasher::finish(&hasher).max(1);
    IMPORTED
        .get_or_init(|| Mutex::new(FxHashMap::default()))
        .lock()
        .expect("imported commands mutex")
        .entry(key)
        .or_insert_with(|| ImportedCommands {
            base,
            names: names.into(),
        });
    key
}

/// Whether `overlay`, or an overlay under it, has `name` because a loaded file
/// imports `command`, or any command without one.
pub(crate) fn overlay_imports(mut overlay: u64, name: &str, command: Option<&str>) -> bool {
    while let Some(imported) = imported_commands(overlay) {
        if (imported.names.iter())
            .any(|(bare, from)| bare == name && command.is_none_or(|command| from == command))
        {
            return true;
        }
        overlay = imported.base;
    }
    false
}

impl ImportedCommands {
    fn registry(
        &self,
        profile: &'static DialectProfile,
        overlay: u64,
    ) -> Option<Arc<CommandRegistry>> {
        let base = registry_for_profile_if_built(profile, self.base)?;
        let mut registry = base.with_core_surface(&[], &base);
        for (name, command) in self.names.iter() {
            for spec in base.specs(command) {
                registry.insert_static(imported_spec(name, spec));
            }
        }
        registry.set_overlay(overlay);
        let map = REGISTRIES.get_or_init(|| Mutex::new(FxHashMap::default()));
        let mut guard = map.lock().expect("registry cache mutex");
        prune_overlays(&mut guard, overlay);
        let handle = guard
            .entry((profile.name, overlay))
            .or_insert_with(|| Arc::new(registry));
        Some(Arc::clone(handle))
    }
}

/// `spec` under the name an import gives it, made once for the process. The
/// file that made the import has loaded the package, so the name needs none.
fn imported_spec(name: &str, spec: &'static CommandSpec) -> &'static CommandSpec {
    type Specs = FxHashMap<(String, usize), &'static CommandSpec>;
    static SPECS: OnceLock<Mutex<Specs>> = OnceLock::new();
    SPECS
        .get_or_init(|| Mutex::new(FxHashMap::default()))
        .lock()
        .expect("imported spec mutex")
        .entry((name.to_owned(), std::ptr::from_ref(spec).addr()))
        .or_insert_with(|| {
            Box::leak(Box::new(CommandSpec {
                name: Box::leak(name.to_owned().into_boxed_str()),
                required_package: None,
                ..spec.clone()
            }))
        })
}

/// Return the cached registry for `profile` **plus a caller-supplied overlay**,
/// building it on first use and keyed by `(profile, overlay)`.
///
/// `overlay` is an opaque content identity for whatever `extend` adds:
/// same number, same registry, and `0` means "no overlay" and is exactly
/// [`registry_for_profile`]. `extend` runs once per distinct key, after the
/// profile's own layers and before the profile stamp, so an overlaid spec
/// lands last in its name's spec list and therefore wins
/// [`CommandRegistry::get`] — which is what lets an overlay *replace* a
/// shipped command when it means to.
///
/// # Why this lives here, and takes a closure
///
/// The one caller today is `tcl-spectcl`, inserting a workspace's `SpecTcl`
/// packs (`docs/design/registry/spec-packs.md`: packs layer into the per-profile cached
/// registry at **workspace scope**, never the per-document overlay path stubs
/// use). This crate must not depend on that one — the registry is the bottom
/// of the stack — so the extension arrives as a closure and the identity as a
/// number the caller computes. Any future workspace-scope source of specs uses
/// the same door.
///
/// # Memory
///
/// Entries are **refcounted, not leaked**. Each generation is an
/// [`Arc<CommandRegistry>`]: the table holds one reference and every consumer
/// that asked for it holds another for as long as it is using it. A
/// generation is *retired* — its memory actually returned — once
/// [`prune_overlays`] has dropped the table's handle to it **and** the last
/// analysis still walking with it has finished. Both halves matter: dropping
/// the table entry alone frees nothing while a request is mid-flight, and a
/// request finishing frees nothing while the table still indexes the key.
///
/// This is what bounds the overlay axis, which is bounded by *user edits*
/// rather than by a catalogue: each distinct pack-set content the server sees
/// costs one more generation, and saving a pack a hundred times would
/// otherwise cost a hundred resident registries until restart. Since specs are
/// interned, a generation is cheap (~261 kB, indexing shared `&'static
/// CommandSpec`s under `&'static str` keys) — but cheap is not free, and
/// unbounded multiples of cheap is the bug this closes.
///
/// The profile axis (`overlay == 0`) is a closed set, is retained
/// unconditionally by the sweep, and is additionally promoted to `&'static`
/// by [`registry_for_profile`]. Those entries are resident for the process by
/// design, which is correct: there are as many of them as there are dialects.
pub fn registry_for_profile_with_overlay(
    profile: &'static DialectProfile,
    overlay: u64,
    extend: impl FnOnce(&mut CommandRegistry),
) -> Arc<CommandRegistry> {
    let map = REGISTRIES.get_or_init(|| Mutex::new(FxHashMap::default()));
    let mut guard = map.lock().expect("registry cache mutex");
    let key = (profile.name, overlay);
    if let Some(r) = guard.get(&key) {
        return Arc::clone(r);
    }

    let mut registry = CommandRegistry::build_default();
    for &layer in profile.base_layers {
        registry.load_surface(layer);
    }
    extend(&mut registry);
    registry.set_profile(profile);
    registry.set_overlay(overlay);
    let handle = Arc::new(registry);

    prune_overlays(&mut guard, overlay);
    guard.insert(key, Arc::clone(&handle));
    if overlay != 0 {
        OVERLAY_EPOCH.fetch_add(1, Ordering::AcqRel);
    }
    handle
}

/// Drop indexed overlays past [`OVERLAY_LIMIT`], keeping every un-overlaid
/// entry (one per dialect profile, a closed set) and the overlay being built
/// right now.
///
/// This both bounds the table — lookups stay cheap — and is the
/// *reclaiming* half of the memory behaviour described above: removing the
/// entry drops the table's reference, so the generation is freed as soon as
/// the last consumer holding a handle to it finishes.
///
/// Retaining `current` is load-bearing, not tidiness: a reload builds all ~17
/// dialect profiles for one pack key in a loop, so a sweep that dropped every
/// overlay could fire partway through and evict the profiles this very key had
/// already built. Those lookups then miss, [`registry_for_profile_if_built`]
/// returns `None`, and the analyser reads the plain registry — every pack and
/// EDA command unknown until something happened to rebuild that profile — while
/// a compile reports the miss.
fn prune_overlays(map: &mut RegistryTable, current: u64) {
    if map.len() >= OVERLAY_LIMIT {
        let before = map.len();
        map.retain(|(_, overlay), _| *overlay == 0 || *overlay == current);
        if map.len() != before {
            OVERLAY_EPOCH.fetch_add(1, Ordering::AcqRel);
        }
    }
}

/// How many `(profile, overlay)` entries the lookup table indexes before it
/// drops the overlaid ones. Generous: a workspace has one pack set at a time,
/// so reaching this at all means a long editing session on a pack.
const OVERLAY_LIMIT: usize = 64;

/// The command specs a crate above the registry has compiled in for a core
/// family's own surface, and how many times that set has changed.
struct CoreSurfaceSpecs {
    generation: u64,
    specs: Vec<&'static CommandSpec>,
}

static CORE_SURFACE: RwLock<CoreSurfaceSpecs> = RwLock::new(CoreSurfaceSpecs {
    generation: 0,
    specs: Vec::new(),
});

/// Register the command specs of a core family's own compiled-in surface —
/// the commands a family adds to what it inherits from its ancestor, written
/// as a pack a crate above the registry loads.
///
/// A spec belongs to every family it has a [`SpecProvider::Core`] row for. The
/// registry assembled for a document whose environment has that core family
/// carries those specs; no other registry does, so a catalogue profile's
/// surface, the plain Tcl store and every other family are untouched.
///
/// Registering the same specs again changes nothing. Registering a different
/// set replaces the previous one and advances
/// [`core_surface_generation`], which the assembled-generation caches key on.
/// Returns the generation after the call.
pub fn register_core_surface_specs(specs: Vec<&'static CommandSpec>) -> u64 {
    let mut guard = CORE_SURFACE.write().unwrap_or_else(PoisonError::into_inner);
    let unchanged = guard.specs.len() == specs.len()
        && guard
            .specs
            .iter()
            .zip(&specs)
            .all(|(held, offered)| std::ptr::eq(*held, *offered));
    if !unchanged {
        guard.specs = specs;
        guard.generation += 1;
    }
    guard.generation
}

/// How many times the registered core-surface specs have changed; `0` before
/// anything registers.
#[must_use]
pub fn core_surface_generation() -> u64 {
    CORE_SURFACE
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .generation
}

/// The registered generation and every registered spec, read under one lock.
pub(crate) fn core_surface_specs() -> (u64, Vec<&'static CommandSpec>) {
    let guard = CORE_SURFACE.read().unwrap_or_else(PoisonError::into_inner);
    (guard.generation, guard.specs.clone())
}

/// The registered generation and the specs that have a core row for `family`,
/// read under one lock so the pair describes one registered set.
fn core_surface_for(family: Family) -> (u64, Vec<&'static CommandSpec>) {
    let guard = CORE_SURFACE.read().unwrap_or_else(PoisonError::into_inner);
    let specs = guard
        .specs
        .iter()
        .copied()
        .filter(|spec| {
            spec.surface.is_some_and(|rows| {
                rows.iter()
                    .any(|row| row.provider == SpecProvider::Core(family))
            })
        })
        .collect();
    (guard.generation, specs)
}

/// The identity of one core-surface store: the `(profile, overlay)` store it
/// extends, the family whose specs it carries, and the registered generation.
type CoreSurfaceKey = (&'static str, u64, Family, u64);

static CORE_SURFACE_REGISTRIES: OnceLock<Mutex<FxHashMap<CoreSurfaceKey, Arc<CommandRegistry>>>> =
    OnceLock::new();

/// `base` — the `(profile, overlay)` store — with `family`'s registered
/// core-surface specs indexed beneath its pack overlay, or `base` itself when
/// the family has none.
///
/// The derived store is built from the profile's un-overlaid store, with the
/// specs and then the overlay indexed over it, so a pack's row for a name the
/// family also owns ranks after the compiled-in row on a registration-order
/// tie.
///
/// Cached on the store's identity and the registered generation, so every
/// document of one family shares one store, and a set registered after a
/// store was first read is picked up by the next read instead of being missed
/// for the life of the process.
#[must_use]
pub(crate) fn registry_with_core_surface(
    base: Arc<CommandRegistry>,
    profile: &'static DialectProfile,
    overlay: u64,
    family: Family,
) -> Arc<CommandRegistry> {
    let (generation, specs) = core_surface_for(family);
    if specs.is_empty() {
        return base;
    }
    // Fetched before the cache lock is taken, so this never holds it while
    // reaching for the profile cache's.
    let unoverlaid = if overlay == 0 {
        Arc::clone(&base)
    } else {
        registry_handle_for_profile(profile)
    };
    let map = CORE_SURFACE_REGISTRIES.get_or_init(|| Mutex::new(FxHashMap::default()));
    let key: CoreSurfaceKey = (profile.name, overlay, family, generation);
    let mut guard = map.lock().expect("core surface registry cache mutex");
    if let Some(held) = guard.get(&key) {
        return Arc::clone(held);
    }
    if guard.len() >= OVERLAY_LIMIT {
        guard.retain(|&(_, held_overlay, _, held_generation), _| {
            held_generation == generation && (held_overlay == 0 || held_overlay == overlay)
        });
    }
    let derived = Arc::new(unoverlaid.with_core_surface(&specs, &base));
    guard.insert(key, Arc::clone(&derived));
    derived
}

/// Every command a safe interpreter hides, sorted.
///
/// The generic query behind both engines' `interp create -safe`: the set is
/// `Traits::SAFE_INTERP_HIDDEN`, and no
/// consumer spells a command name. C's own set is `CmdInfo` rows lacking
/// `CMD_IS_SAFE` plus the whole-command rows of `unsafeEnsembleCommands`
/// (`tclBasic.c`), which is exactly what the trait records.
///
/// Deliberately **release-agnostic**: it is the union over every modelled
/// release, and a caller narrows it by asking whether the command is
/// actually present in the interpreter being made safe. That is not a
/// shortcut — a release-gated command such as `unload` (8.5+) or `zipfs`
/// (9.0+) is not registered under an older pin, so filtering by registration
/// reproduces the measured per-release sets without a second availability
/// rule. Measured on the reference interpreters
/// (`interp create -safe s; lsort [interp hidden s]`, top-level command
/// names only):
///
/// | release | hidden |
/// |---|---|
/// | 8.4.20 | the twelve below, minus `unload` and `zipfs` |
/// | 8.5.19, 8.6.14 | + `unload` |
/// | 9.0.4 | + `zipfs` |
/// | 9.1b0 | + `clock` |
///
/// 9.1's `clock` is **not** in this set and must not be: 9.1 hides the C
/// `clock` and immediately re-provides a safe one, so `clock format 0 -gmt 1`
/// works inside a 9.1 safe child exactly as it does inside an 8.6 one
/// (measured). The trait means "not callable in a safe interpreter", and
/// `clock` is callable; putting it here would make the analyser's
/// safe-context walk report a false positive on working code. Its presence
/// in `interp hidden` is an artefact of the safe base's hide-then-alias, not
/// of unsafety.
#[must_use]
pub fn safe_interp_hidden_commands() -> &'static [&'static str] {
    static HIDDEN: OnceLock<Vec<&'static str>> = OnceLock::new();
    HIDDEN.get_or_init(|| {
        // The default build carries every plain-Tcl release's commands; the
        // trait itself is release-invariant, so no profile is needed.
        let registry = crate::CommandRegistry::build_default();
        let mut names: Vec<&'static str> = registry
            .commands_with_trait(crate::Traits::SAFE_INTERP_HIDDEN)
            .into_iter()
            // The registry's own names are `'static` string literals from the
            // compiled specs; `commands_with_trait` merely reborrows them
            // through `&self`, so look each one back up to recover the
            // lifetime rather than leaking a copy.
            .filter_map(|name| registry.get(name).map(|spec| spec.name))
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROBE_NAME: &str = "core-surface-probe";
    const JIM_ONLY: &[tcl_dialect::model::SpecSurface] =
        &[tcl_dialect::model::SpecSurface::core(Family::Jim)];

    /// One spec, registered by every test that needs it, so concurrent
    /// tests register the same set rather than replacing each other's.
    fn probe_specs() -> Vec<&'static CommandSpec> {
        static PROBE: OnceLock<&'static CommandSpec> = OnceLock::new();
        let spec = *PROBE.get_or_init(|| {
            Box::leak(Box::new(CommandSpec {
                name: PROBE_NAME,
                surface: Some(JIM_ONLY),
                ..CommandSpec::DEFAULT
            }))
        });
        vec![spec]
    }

    /// Registering the same specs again leaves the generation where it was,
    /// so a republished pack set does not rebuild every jim generation.
    #[test]
    fn registering_the_same_core_surface_twice_changes_nothing() {
        let first = register_core_surface_specs(probe_specs());
        assert!(first >= 1);
        assert_eq!(register_core_surface_specs(probe_specs()), first);
        assert_eq!(core_surface_generation(), first);
    }

    /// A family's registered surface reaches the store of that family's
    /// documents and no other: the catalogue stores are the very handles
    /// the profile cache owns, and the plain Tcl store gains nothing.
    #[test]
    fn a_family_carries_its_own_surface_and_no_other_family_does() {
        register_core_surface_specs(probe_specs());
        let jim = crate::model::ingress::resolve_environment("jim").default_context_registry();
        assert!(
            jim.commands().get(PROBE_NAME).is_some(),
            "the jim store holds its own family's spec"
        );
        assert!(jim.resolve_command(PROBE_NAME).is_some());

        for environment in ["tcl8.6", "tcl9.0", "tcl", "tk", "f5-irules", "expect"] {
            let generation =
                crate::model::ingress::resolve_environment(environment).default_context_registry();
            assert!(
                generation.commands().get(PROBE_NAME).is_none(),
                "{environment}: another family's own spec is not in its store"
            );
            assert!(generation.resolve_command(PROBE_NAME).is_none());
        }

        let tcl86 = crate::model::ingress::resolve_environment("tcl8.6").default_context_registry();
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").expect("catalogue profile");
        assert!(
            Arc::ptr_eq(tcl86.commands(), &registry_handle_for_profile(profile)),
            "a catalogue environment still shares the profile cache's store"
        );
    }

    /// A registered spec is a command in some dialect, so a name only a
    /// family's own surface offers is known, and its providers name that
    /// family, in every registry's any-dialect universe.
    #[test]
    fn the_any_dialect_universe_includes_the_registered_core_surface() {
        register_core_surface_specs(probe_specs());
        let registry = CommandRegistry::build_default();
        assert!(registry.known_in_any_dialect(PROBE_NAME));
        assert!(registry.known_in_any_dialect("set"), "compiled names stay");
        let offered = registry
            .providers_in_any_dialect(PROBE_NAME)
            .expect("the registered name has providers");
        assert_eq!(
            offered.providers,
            [tcl_dialect::model::SpecProvider::Core(Family::Jim)]
        );
        assert!(!offered.unrestricted);
        assert!(!registry.known_in_any_dialect("core-surface-unregistered"));
    }

    /// The jim store is the plain store plus the registered specs: every
    /// name the plain store has is still there, and the plain store is not
    /// the same allocation.
    #[test]
    fn the_core_surface_store_extends_the_plain_store_without_replacing_it() {
        register_core_surface_specs(probe_specs());
        let plain = crate::model::ingress::resolve_environment("tcl").default_context_registry();
        let jim = crate::model::ingress::resolve_environment("jim").default_context_registry();
        assert!(!Arc::ptr_eq(plain.commands(), jim.commands()));
        for name in plain.commands().command_names() {
            assert!(jim.commands().get(name).is_some(), "{name}");
        }
        assert_eq!(
            jim.commands().command_names().count(),
            plain.commands().command_names().count() + 1,
            "one registered name more than the plain store"
        );
    }

    /// A pack's row for a name the family's own surface also carries wins
    /// where registration order decides, as a pack's row wins over the
    /// shipped data it shadows: the compiled-in row is indexed beneath the
    /// overlay, not after it.
    ///
    /// Built from the handles directly: the overlay table is swept by tests
    /// that flood it, so a look-up after the install could miss.
    #[test]
    fn a_pack_row_outranks_the_core_surface_row_it_ties_with() {
        use tcl_dialect::model::SurfaceQuery;
        const OVERLAY: u64 = 0x00A8_0001;
        let compiled_in = probe_specs()[0];
        register_core_surface_specs(probe_specs());
        let pack_row: &'static CommandSpec = Box::leak(Box::new(CommandSpec {
            name: PROBE_NAME,
            surface: Some(JIM_ONLY),
            ..CommandSpec::DEFAULT
        }));
        let profile = DialectProfile::plain_tcl();
        let overlaid = registry_for_profile_with_overlay(profile, OVERLAY, |registry| {
            registry.insert_static(pack_row);
        });
        let jim = SurfaceQuery::core(Family::Jim, "0.84");

        let with_pack = registry_with_core_surface(overlaid, profile, OVERLAY, Family::Jim);
        let winner = with_pack.get_for_surface(PROBE_NAME, Some(jim));
        assert!(winner.is_some_and(|spec| std::ptr::eq(spec, pack_row)));
        assert!(
            with_pack
                .get(PROBE_NAME)
                .is_some_and(|spec| std::ptr::eq(spec, pack_row)),
            "a dialect-blind lookup answers with the pack row too"
        );

        let plain = registry_with_core_surface(
            registry_handle_for_profile(profile),
            profile,
            0,
            Family::Jim,
        );
        let winner = plain.get_for_surface(PROBE_NAME, Some(jim));
        assert!(
            winner.is_some_and(|spec| std::ptr::eq(spec, compiled_in)),
            "without the overlay the compiled-in row answers"
        );
    }

    /// Crossing [`OVERLAY_LIMIT`] mid-reload must not evict the overlay being
    /// built.
    ///
    /// One reload installs a single pack key across every dialect profile in a
    /// loop, so the sweep can fire partway through that loop. Before this, it
    /// dropped *every* overlaid entry — including the profiles the in-flight
    /// key had already built — and those commands went silently unknown.
    ///
    /// Driven through [`prune_overlays`] against a table of synthetic keys
    /// rather than by building 65 real registries: the entries all point at
    /// one leaked registry, so this exercises the real threshold and the real
    /// predicate for the cost of a single build.
    #[test]
    fn pruning_keeps_the_overlay_being_built() {
        const CURRENT: u64 = 0x00C0_FFEE;
        const OLD: u64 = 0x00DE_CAF0;

        let one = Arc::new(CommandRegistry::build_default());
        let mut map = RegistryTable::default();

        // A closed set of un-overlaid entries, the profiles this reload has
        // already built for the current key, and a long tail of stale ones
        // from earlier edits — together past the cap.
        let profiles: Vec<&'static str> = DialectProfile::all()
            .iter()
            .map(|profile| profile.name)
            .collect();
        assert!(profiles.len() >= 2, "the catalogue must have real profiles");
        for name in &profiles {
            map.insert((name, 0), Arc::clone(&one));
            map.insert((name, CURRENT), Arc::clone(&one));
        }
        for stale in 0..OVERLAY_LIMIT as u64 {
            map.insert((profiles[0], OLD + stale), Arc::clone(&one));
        }
        assert!(map.len() >= OVERLAY_LIMIT, "the fill must cross the cap");

        prune_overlays(&mut map, CURRENT);

        for name in &profiles {
            assert!(
                map.contains_key(&(name, CURRENT)),
                "profile {name} lost the overlay being built"
            );
            assert!(
                map.contains_key(&(name, 0)),
                "profile {name} lost its un-overlaid entry"
            );
        }
        assert!(
            !map.contains_key(&(profiles[0], OLD)),
            "a stale overlay must not survive the sweep"
        );
    }

    /// A superseded overlay generation is **retired**, not leaked.
    ///
    /// This is the falsifiable core of the ownership half of the change. It
    /// asserts both halves of the retirement condition separately, because
    /// either one alone would be a bug:
    ///
    /// * while a holder is still walking with the generation, eviction from
    ///   the table must **not** free it (a live analysis reading freed specs
    ///   is the failure mode the `&'static` was protecting against); and
    /// * once the table has evicted it *and* the last holder drops, the
    ///   allocation must actually go away.
    ///
    /// Driven end to end through the public door rather than by poking
    /// [`prune_overlays`] with a synthetic map: the claim under test is about
    /// what the cache does to a real generation, so the sweep is provoked the
    /// way a long pack-editing session provokes it — distinct overlay keys
    /// until the table crosses [`OVERLAY_LIMIT`].
    #[test]
    fn a_superseded_overlay_generation_is_retired() {
        const WATCHED: u64 = 0x5EED_0001;
        const FILL_BASE: u64 = 0x6000_0000;

        let profile = crate::model::ingress::resolve_environment("tcl").analyser_profile();

        // The plain entry for this profile, captured before anything is
        // swept, so we can prove the sweep left it exactly where it was.
        let plain = registry_handle_for_profile(profile);

        let generation = registry_for_profile_with_overlay(profile, WATCHED, |_| {});
        let watch = Arc::downgrade(&generation);
        assert!(
            registry_for_profile_if_built(profile, WATCHED).is_some(),
            "the generation must be indexed before it can be superseded"
        );

        // Supersede it: fresh pack contents, one distinct key at a time,
        // until the sweep fires and lets go of the watched one.
        let mut built = 0_u64;
        while registry_for_profile_if_built(profile, WATCHED).is_some() {
            built += 1;
            assert!(
                built < 4 * OVERLAY_LIMIT as u64,
                "the sweep never dropped the watched generation after {built} builds"
            );
            let _ = registry_for_profile_with_overlay(profile, FILL_BASE + built, |_| {});
        }

        // The table has let go. This test still holds the handle, and that
        // alone must keep the generation alive and readable.
        let alive = watch.upgrade().expect("a live holder must keep it alive");
        assert!(
            alive.get("set").is_some(),
            "an evicted-but-held generation must still be usable"
        );
        drop(alive);

        // Last holder finishes.
        drop(generation);
        assert!(
            watch.upgrade().is_none(),
            "a superseded generation outlived its last holder — it leaked"
        );

        // The plain axis is a closed set and the sweep retains it
        // unconditionally: same allocation, not a rebuild.
        let map = REGISTRIES.get_or_init(|| Mutex::new(FxHashMap::default()));
        let guard = map.lock().expect("registry cache mutex");
        let still = guard
            .get(&(profile.name, 0))
            .expect("the sweep evicted an un-overlaid entry");
        assert!(
            Arc::ptr_eq(still, &plain),
            "the un-overlaid entry was replaced rather than retained"
        );
    }

    #[test]
    fn an_imported_command_has_its_bare_name_and_needs_no_package() {
        let profile = crate::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let pair = |name: &str| (name.to_owned(), format!("tcltest::{name}"));
        assert_eq!(overlay_with_imports(7, &[]), 7);
        let key = overlay_with_imports(0, &[pair("test"), pair("makeFile")]);
        assert_eq!(
            key,
            overlay_with_imports(0, &[pair("makeFile"), pair("test")])
        );
        assert_ne!(key, overlay_with_imports(0, &[pair("test")]));

        let registry = registry_for_profile_if_built(profile, key).unwrap();
        assert_eq!(registry.overlay_generation(), Some(key));
        let [test] = registry.specs("test") else {
            panic!("one `test`");
        };
        assert!(test.required_package.is_none());
        let qualified = registry.specs("tcltest::test");
        assert_eq!(test.hover, qualified[0].hover);
        assert!(qualified[0].required_package.is_some());
        let plain = registry_for_profile_if_built(profile, 0).unwrap();
        assert!(plain.specs("test").is_empty());
        assert!(registry.is_loaded_import("test", "tcltest::test"));
        assert!(!registry.is_loaded_import("test", "other::test"));
        assert!(!plain.is_loaded_import("test", "tcltest::test"));
        assert!(registry.has_loaded_import("test") && !registry.has_loaded_import("lindex"));
        assert!(!plain.has_loaded_import("test"));
        let over = overlay_with_imports(key, &[pair("removeFile")]);
        assert!(overlay_imports(over, "test", Some("tcltest::test")));
        let imported: Vec<_> = plain.importable_commands("::tcltest", "make*").collect();
        assert!(
            imported.contains(&("makeFile", "tcltest::makeFile")),
            "{imported:?}"
        );
    }

    /// The epoch moves when an overlay generation is installed and when a
    /// sweep retires any. Other tests in this process install overlays too,
    /// so only moves are asserted, never that it stood still.
    #[test]
    fn installing_and_retiring_an_overlay_moves_the_epoch() {
        const INSTALLED: u64 = 0x0E90_0001;
        let profile = crate::model::ingress::resolve_environment("tcl8.5").analyser_profile();

        let before = overlay_epoch();
        let _ = registry_for_profile_with_overlay(profile, INSTALLED, |_| {});
        assert_ne!(
            overlay_epoch(),
            before,
            "an overlay installed moves the epoch"
        );

        let mut map = RegistryTable::default();
        let one = Arc::new(CommandRegistry::build_default());
        for stale in 0..OVERLAY_LIMIT as u64 {
            map.insert((profile.name, 0x0E91_0000 + stale), Arc::clone(&one));
        }
        let before_sweep = overlay_epoch();
        prune_overlays(&mut map, 0x0E92_0000);
        assert_ne!(
            overlay_epoch(),
            before_sweep,
            "a sweep that retired overlays moves the epoch"
        );
    }
}
