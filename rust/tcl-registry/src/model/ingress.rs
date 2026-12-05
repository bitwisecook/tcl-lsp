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

//! Shared dialect-name ingress for compiler, LSP, editor and persisted inputs.
//!
//! One live [`EnvironmentRegistry`] resolves canonical IDs, aliases and editor
//! identities. The resolved environment supplies its [`ContextRegistry`],
//! availability, grammar and interned [`DialectProfile`]; raw input spelling
//! cannot independently reconstruct those facts. Unknown and empty inputs use
//! the lenient Tcl sink. Checked callers use [`resolve_known_environment`].
//!
//! This owner lives in `tcl-registry` because the environment definition and
//! command-store generation must travel together. `tcl-dialect` supplies the
//! definition without depending on the Registry.
//!
//! Tk availability comes from its package placement. The Tk environment retains
//! its additive unit profile and permissive analyser-profile interop. Malformed
//! library-version overrides use the axis defaults.
//!
//! [`DialectProfile`]: tcl_dialect::DialectProfile

use crate::model::context::AuthoringScope;
use std::sync::{Arc, Mutex, OnceLock};

use rustc_hash::FxHashMap;

use tcl_dialect::model::{
    DialectPoint, EnvironmentDefinition, EnvironmentIdentity, EnvironmentRegistry,
    LENIENT_ENVIRONMENT_ID,
};
use tcl_dialect::{DialectProfile, DialectProfileKey, LexerGrammar, LibraryVersionOverrides};

use crate::model::assembly::{
    ContextRegistry, OverlayMiss, registry_for_environment_with_surfaces,
};
use crate::model::context::{KeyedVersions, ResolvedContext};

/// The **live** environment registry: the compiled seed set at
/// generation 0 until a pack registers environments through
/// [`crate::model::registration::register_environments`] (the
/// dynamic-environment channel), then each registration's rebuilt
/// registry at the next generation. Every resolve below reads the live
/// value, so a registered environment becomes resolvable — and its
/// generation bump invalidates downstream generation caches — with no
/// second wiring.
#[must_use]
pub fn environments() -> Arc<EnvironmentRegistry> {
    crate::model::registration::live_environments()
}

/// The environments a user can select, read from the **live** registry: every
/// environment except the lenient sink, languages before tool shells, canonical
/// id ascending within a kind
/// ([`EnvironmentRegistry::selectable`]). The list every runtime picker and
/// status payload is built from, so an environment a pack registers appears
/// in it with no second wiring.
#[must_use]
pub fn selectable_environments() -> Vec<Arc<EnvironmentDefinition>> {
    environments().selectable()
}

/// One resolved document environment: the definition plus the identity
/// its registry generations key on.
#[derive(Debug, Clone)]
pub struct DocumentEnvironment {
    /// The resolved definition.
    pub definition: Arc<EnvironmentDefinition>,
    /// The `(id, generation, overlay)` identity for generation caching.
    pub identity: EnvironmentIdentity,
    inherited_surfaces: tcl_dialect::model::inherited_surface::InheritedSurfaceSnapshot,
}

/// Resolve a user-written dialect name — canonical id, alias, or editor
/// language id — to its environment. Unknown names and the empty string
/// resolve to the lenient `tcl` environment.
#[must_use]
pub fn resolve_environment(name: &str) -> DocumentEnvironment {
    let registry = environments();
    let definition = registry.resolve(name).unwrap_or_else(|| {
        registry
            .resolve(LENIENT_ENVIRONMENT_ID)
            .expect("the compiled catalogue seeds the lenient `tcl` environment")
    });
    let identity = registry.identity_of(&definition);
    DocumentEnvironment {
        definition,
        identity,
        inherited_surfaces:
            tcl_dialect::model::inherited_surface::InheritedSurfaceSnapshot::capture(),
    }
}

/// The interned profile a document of `name` threads.
///
/// The environment-model face of the old ingress
/// (`resolve_known(name).unwrap_or_else(|| by_name(name))`): the resolved
/// environment's [`unit_profile`], which is its same-named catalogue
/// profile, the typed additive `tk` profile for the `tk` environment, and
/// the permissive fallback for the model-only and unknown names. Pinned to
/// the old answer for every catalogue name, alias, `tk`, and the
/// unknown-name sink by `tcl_registry::model::ingress`'s
/// `unit_profile_reproduces_the_old_lsp_ingress`.
///
/// The name validators are already gone; the profile itself is retiring in
/// turn, with consumers moving to the environment and its
/// [`ResolvedContext`](ResolvedContext) queries.
///
/// [`unit_profile`]: tcl_registry::model::DocumentEnvironment::unit_profile
#[must_use]
pub fn profile_for_dialect(name: &str) -> &'static tcl_dialect::DialectProfile {
    resolve_environment(name).unit_profile()
}

/// [`profile_for_dialect`] for the inputs where an *empty* name means "this
/// build named no dialect", which is not the same as naming plain Tcl.
///
/// The compiler's `UnitBuildOptions::dialect` and the lowering entry points
/// draw that distinction: an unstated dialect selects no semantic dialect bit
/// at all, while plain Tcl is a real profile. Salsa stores the document's
/// dialect as a `String` (it is an input, so it must own its value and hash),
/// so this is the conversion at every read of one.
#[must_use]
pub fn optional_profile_for_dialect(name: &str) -> Option<&'static tcl_dialect::DialectProfile> {
    (!name.is_empty()).then(|| profile_for_dialect(name))
}

/// The profile a **stated** dialect names — `None` when `name` states no
/// dialect at all (empty, unknown, or the lenient `tcl` spelling).
///
/// The environment-derived replacement for `DialectProfile::resolve_known`:
/// the consumers passing an `Option<&DialectProfile>` that
/// means "the dialect this build selected, if any" — the compiler's
/// interprocedural, compiler-checks and optimiser entry points — read it
/// here. Distinct from [`optional_profile_for_dialect`], which answers
/// `Some(fallback)` for an unknown name because *its* `None` means only
/// "the caller stated no name at all".
#[must_use]
pub fn stated_profile_for_dialect(name: &str) -> Option<&'static tcl_dialect::DialectProfile> {
    resolve_environment(name).stated_profile()
}

/// The command **store** a document of `dialect` is analysed against —
/// [`static_context_for`]'s spec content, for the consumers that read raw
/// spec data (name sets, ensemble tables, hover text) rather than asking
/// availability questions.
#[must_use]
pub fn registry_for_dialect(dialect: &str) -> &'static crate::CommandRegistry {
    static_context_for(dialect).commands()
}

/// The command **store** a document of `dialect`'s profile is analysed
/// against — [`static_context_for_profile`]'s spec content, for the
/// consumers that read raw spec data (name sets, ensemble tables, hover
/// text) rather than asking availability questions.
#[must_use]
pub fn registry_for_dialect_profile(
    dialect: &tcl_dialect::DialectProfile,
) -> &'static crate::CommandRegistry {
    static_context_for_profile(dialect).commands()
}

/// Whether `name` resolves to a real environment — the one name
/// *validator* for the settings, `setDialect`, and CLI ingresses that must
/// reject an unknown spelling rather than silently serve the lenient
/// fallback [`resolve_environment`] hands back.
#[must_use]
pub fn is_known_environment_name(name: &str) -> bool {
    environments().resolve(name).is_some()
}

/// Resolve `name` only when it names a real environment — the
/// `Option`-returning form for ingresses that distinguish "unstated" from
/// "plain Tcl" (an empty dialect string, an absent setting).
#[must_use]
pub fn resolve_known_environment(name: &str) -> Option<DocumentEnvironment> {
    let registry = environments();
    resolve_known_environment_in(&registry, name)
}

fn resolve_known_environment_in(
    registry: &EnvironmentRegistry,
    name: &str,
) -> Option<DocumentEnvironment> {
    let definition = registry.resolve(name)?;
    let identity = registry.identity_of(&definition);
    Some(DocumentEnvironment {
        definition,
        identity,
        inherited_surfaces:
            tcl_dialect::model::inherited_surface::InheritedSurfaceSnapshot::capture(),
    })
}

/// Resolve a client's `languageId` to the environment it names: a canonical
/// id, a contributed editor identity, or a contributed language id the
/// environment lists among its
/// [`EnvironmentDefinition::selecting_identities`]. `None` when it names
/// none.
///
/// A plain alias is not a language id. `irules` resolves through
/// [`resolve_known_environment`] wherever a dialect *name* is accepted, but no
/// editor contributes it, and taking it here would let a client select an
/// environment through a spelling the contribution manifest never declares.
#[must_use]
pub fn resolve_language_id(language_id: &str) -> Option<DocumentEnvironment> {
    resolve_known_environment(language_id)
        .filter(|environment| environment.is_contributed_identity(language_id))
}

impl DocumentEnvironment {
    // Reborrow the actual environment/identity and already held roster input.
    // Sibling assembly paths must not sample a different global observation.
    pub(crate) fn from_resolved_with_inherited_surfaces(
        definition: Arc<EnvironmentDefinition>,
        identity: EnvironmentIdentity,
        inherited_surfaces: tcl_dialect::model::inherited_surface::InheritedSurfaceSnapshot,
    ) -> Self {
        Self {
            definition,
            identity,
            inherited_surfaces,
        }
    }

    /// Whether this is the `tk` environment — an **identity** question
    /// (the `wish` ingress), never an availability one.
    ///
    /// Every availability reader lives on the
    /// placement queries on the resolved context, not this predicate: "is Tk in this
    /// document's world?" is `ResolvedContext::package_active("Tk")`, "is
    /// it there without a `package require`?" is
    /// `ResolvedContext::ambient_package("Tk")`, and "could this
    /// environment host it at all?" is
    /// `ResolvedContext::can_host_package("Tk")`. What is left is the two
    /// places that genuinely ask which environment this is: the profile
    /// interop below, and the seam's own pins.
    ///
    /// [`ResolvedContext::package_active`]: crate::model::ResolvedContext::package_active
    fn is_tk(&self) -> bool {
        self.definition.id.as_str() == "tk"
    }

    /// The environment's canonical id — the spelling every downstream
    /// cache key, persisted session, and diagnostic label should carry
    /// instead of the raw user string.
    #[must_use]
    pub fn id(&self) -> &str {
        self.definition.id.as_str()
    }

    /// The analyser's interned profile for the resolved environment.
    /// Catalogue environments retain their named profile; model-only Tcl/Tk
    /// IDs retain the permissive fallback. Tk's additive unit profile stays
    /// separate because its availability is a package-placement query.
    /// CLI help filtering and pack-carrying cache keys retain this distinction.
    #[must_use]
    pub fn analyser_profile(&self) -> &'static DialectProfile {
        let id = self.definition.id.as_str();
        if let Some(profile) = DialectProfile::find(id) {
            return profile;
        }
        // An environment with a Tcl ladder but no catalogue row — `jim` —
        // is handed a profile *projected from its point*, under its own
        // name, so every consumer still carrying a `&'static DialectProfile`
        // reads the grammar the document was lexed with, and one that later
        // resolves by `profile.name` reaches the same point.
        //
        // Two environments with a ladder are deliberately *not* projected:
        // `tk` keeps the anonymous fallback here for the cache-key and
        // help-filter reasons above (its grammar reaches the analyser through
        // [`Self::grammar`]); and the lenient `tcl` sink — where the bare
        // name, the empty name and every unknown name land — **is** the
        // fallback, whose identity `DialectProfile::is_fallback` tests by
        // pointer. Its point is 9.0, the fallback's own grammar, so a
        // projection would change nothing but that identity.
        if !self.is_tk()
            && !self.is_lenient()
            && let Some(point) = self.point()
        {
            return projected_profile(self, point);
        }
        DialectProfile::plain_tcl()
    }

    /// The resolved **point** on this environment's core ladder — the
    /// `(family, release, build)` every lexical axis is a function of —
    /// or `None` for an environment with no Tcl ladder at all (`f5-bigip`,
    /// the BIG-IP config surface).
    #[must_use]
    pub fn point(&self) -> Option<DialectPoint> {
        self.definition.point()
    }

    /// The owning environment's default execution release and build. This is
    /// independent of its authoring target set, which can cover the full ladder.
    #[must_use]
    pub fn default_execution_point(&self) -> Option<DialectPoint> {
        self.definition.point()
    }

    /// The grammar this environment's documents are lexed under — **the one
    /// place a document's grammar is born.** Every `LexerConfig` a unit,
    /// the analyser or an LSP provider builds for a document should come
    /// from here (directly, or through the profile this environment hands
    /// out, whose grammar is this by construction), so the lexer, lowering,
    /// codegen and every provider read the same bytes under the same rule.
    ///
    /// The point's grammar when there is a point; otherwise the catalogue
    /// row's, which is the only place a ladder-less dialect states one.
    #[must_use]
    pub fn grammar(&self) -> LexerGrammar {
        self.point()
            .map_or_else(|| self.unit_profile().grammar, DialectPoint::grammar)
    }

    /// The interned profile a compilation unit — and every LSP provider
    /// threading a `DialectProfile` — is built for: as
    /// [`Self::analyser_profile`], except the `tk` environment keeps its
    /// typed additive ingress profile (the old `resolve_known`
    /// promotion), so the unit carries the `tk` **identity** (its name,
    /// display label, and Tk library pins) rather than the anonymous
    /// fallback's.
    ///
    /// The promotion is not what carries Tk's *availability*: the `tk`
    /// environment's ambient placement puts Tk in its own derived point, so
    /// `unit_profile().surface_query()` and
    /// [`Self::document_authoring_scope`] agree by derivation rather than
    /// by injection.
    #[must_use]
    pub fn unit_profile(&self) -> &'static DialectProfile {
        if self.is_tk() {
            DialectProfile::tk()
        } else {
            self.analyser_profile()
        }
    }

    /// Whether `name` is one of this environment's **contributed
    /// identities** — its canonical id, its editor language id or a language
    /// id it lists as selecting it — as opposed to an alias it also answers
    /// to.
    ///
    /// The editor-side ingress (an LSP `languageId`, a contributed file
    /// association) is a claim about a *contributed identity*, under the
    /// fixed-identity rule: `irules` resolves to the `f5-irules`
    /// environment everywhere a dialect *name* is accepted, but it is not a
    /// language id any editor contributes, and an ingress that took it as
    /// one would let a client select an environment through a spelling the
    /// contribution manifest never declares.
    #[must_use]
    pub fn is_contributed_identity(&self, name: &str) -> bool {
        self.definition.id.as_str() == name
            || self
                .definition
                .editor_identity
                .into_iter()
                .chain(self.definition.selecting_identities.iter().copied())
                .any(|identity| identity.as_str() == name)
    }

    /// The **catalogue** profile this environment has, `None` when it has
    /// none — the lenient `tcl` sink, the `tk` environment (a library
    /// surface, never a catalogue entry), and every unknown name that fell
    /// through to the sink.
    ///
    /// The environment-derived face of `DialectProfile::find`, for the
    /// label and projection readers (status surfaces, editor-id maps) that
    /// must render *nothing* rather than the fallback's placeholder. Unlike
    /// [`Self::unit_profile`] it never invents a profile; unlike
    /// [`Self::stated_profile`] it does not promote `tk`.
    #[must_use]
    pub fn catalogue_profile(&self) -> Option<&'static DialectProfile> {
        DialectProfile::find(self.definition.id.as_str())
    }

    /// Whether this is the **lenient** environment — the sink every
    /// unknown, unstated, or explicitly-plain dialect name resolves to.
    ///
    /// The environment-model face of `DialectProfile::is_fallback`, and of
    /// the old `DialectProfile::resolve_known(name) == None` gate: a caller
    /// that must distinguish "this document states a dialect" from "this
    /// document states nothing" asks here (see [`Self::stated_profile`]).
    #[must_use]
    pub fn is_lenient(&self) -> bool {
        self.definition.id.as_str() == LENIENT_ENVIRONMENT_ID
    }

    /// The profile a **stated** dialect names — `None` when the name stated
    /// none (empty, unknown, or the lenient `tcl` environment itself).
    ///
    /// This is exactly the old `DialectProfile::resolve_known(name)` gate,
    /// derived from the resolved environment: the catalogue environments
    /// answer with their own profile, `tk` with the typed additive one, and
    /// the lenient sink with `None`. Consumers that pass an
    /// `Option<&DialectProfile>` meaning "the dialect this build selected,
    /// if any" read it here rather than re-validating the string.
    #[must_use]
    pub fn stated_profile(&self) -> Option<&'static DialectProfile> {
        (!self.is_lenient()).then(|| self.unit_profile())
    }

    /// The **document** authoring mask: the mask of the un-overlaid
    /// generation's [`ResolvedContext`].
    ///
    /// A plain read of the derived point for **every** environment, `tk`
    /// included: the ambient Tk placement puts Tk in `tk`'s own derivation,
    /// so there is no injected copy and
    /// `the_document_point_matches_the_threaded_profile` pins the two equal.
    ///
    /// [`ResolvedContext::authoring_query`]: crate::model::ResolvedContext::authoring_query
    #[must_use]
    pub fn document_authoring_scope(&self) -> AuthoringScope {
        self.default_context_registry().context().authoring_scope()
    }

    /// The context a **document** of this environment is assisted under:
    /// the un-overlaid generation's own context.
    #[must_use]
    pub fn document_context(&self) -> ResolvedContext {
        self.default_context_registry().context().clone()
    }

    /// The keyed-axis pins for this session's library-version overrides.
    /// Malformed overrides use the axis defaults.
    #[must_use]
    pub fn keyed_versions(overrides: &LibraryVersionOverrides) -> KeyedVersions {
        KeyedVersions::from_overrides(overrides).unwrap_or_default()
    }

    /// The registry generation for this environment at `overlay` — the
    /// pack-overlay key threaded exactly as the old
    /// `registry_for_profile_if_built(profile, overlay)` door, except that
    /// a miss is an error: an overlay nothing has installed is not the
    /// un-overlaid generation under another name, and the caller decides
    /// what it may do without the packs. [`Self::plain_context_registry`]
    /// is the generation with no overlay, which cannot miss.
    ///
    /// # Errors
    ///
    /// [`OverlayMiss`] when `overlay` is non-zero and its pack-carrying
    /// store has not been installed for this environment.
    pub fn context_registry(
        &self,
        keyed: &KeyedVersions,
        overlay: u64,
    ) -> Result<Arc<ContextRegistry>, OverlayMiss> {
        registry_for_environment_with_surfaces(
            &self.definition,
            &self.identity,
            keyed,
            overlay,
            self.inherited_surfaces.clone(),
        )
    }

    /// The generation with no pack overlay, at `keyed` — always built, so
    /// there is no miss to answer.
    #[must_use]
    pub fn plain_context_registry(&self, keyed: &KeyedVersions) -> Arc<ContextRegistry> {
        registry_for_environment_with_surfaces(
            &self.definition,
            &self.identity,
            keyed,
            0,
            self.inherited_surfaces.clone(),
        )
        .expect("the un-overlaid generation always builds")
    }

    /// The un-overlaid generation at default keyed axes — the plain
    /// "registry for this document" answer.
    #[must_use]
    pub fn default_context_registry(&self) -> Arc<ContextRegistry> {
        self.plain_context_registry(&KeyedVersions::default())
    }
}

/// The generation a **profile-keyed** consumer reads (default keyed axes,
/// no pack overlay) — transitional plumbing for passes that still receive
/// a resolved [`DialectProfile`] instead of a dialect name (side-effect
/// classification, the fixed iRules handles, the LSP providers that take a
/// `&DialectProfile` argument). Resolve environment placement by name while
/// retaining the supplied execution point and every profile policy in the
/// cache key; projected releases must not collapse onto the default release.
#[must_use]
pub fn context_for_profile(profile: &DialectProfile) -> Arc<ContextRegistry> {
    let environment = resolve_environment(profile.name);
    let key = promotion_key(&environment);
    context_for_profile_in(profile, &environment, key)
}

// Both Arc and static promotion consume this same held environment and exact
// generation observation. Re-resolving a display name here could pair a retired
// key with a replacement definition under that name.
fn context_for_profile_in(
    profile: &DialectProfile,
    environment: &DocumentEnvironment,
    generation: PromotionKey,
) -> Arc<ContextRegistry> {
    type ProfileContextKey = (PromotionKey, DialectProfileKey);
    static CONTEXTS: OnceLock<Mutex<FxHashMap<ProfileContextKey, Arc<ContextRegistry>>>> =
        OnceLock::new();
    let key = (generation, profile.cache_key());
    let cache = CONTEXTS.get_or_init(Default::default);
    if let Some(context) = cache.lock().expect("profile context mutex").get(&key) {
        return Arc::clone(context);
    }
    let base = environment.default_context_registry();
    let context = if base.commands().profile().is_some_and(|selected| {
        selected.cache_key() == profile.cache_key()
            && environment.point() == profile.core_point.or(environment.point())
    }) {
        base
    } else {
        Arc::new(base.project_for_profile(profile.intern()))
    };
    let mut contexts = cache.lock().expect("profile context mutex");
    Arc::clone(contexts.entry(key).or_insert(context))
}

/// A default native target only for an exact profile owned by a known
/// environment. Custom profiles and unknown names cannot inherit the lenient
/// environment's execution contract through name fallback.
#[must_use]
pub fn default_execution_point_for_profile(profile: &DialectProfile) -> Option<DialectPoint> {
    let environment = resolve_known_environment(profile.name)?;
    (profile.cache_key() == environment.unit_profile().cache_key())
        .then(|| environment.default_execution_point())
        .flatten()
}

/// The promotion key: the environment's canonical id and the two
/// generation axes an un-overlaid assembly answers under — the environment
/// registry's and the surface rosters'.
type PromotionKey = (String, u64, u64);

/// The surface-roster generation `environment`'s answers move with — `0`
/// for an environment no roster can reach.
///
/// [`ResolvedContext::inherited_surface_admits`] consults a roster only
/// for a family that *reimplements* an ancestor; a fork, a family with no
/// ancestry, and every environment with no core all answer `true` before
/// looking. Carrying the axis for those would rebuild each of their
/// promoted views — and, on a pack publication, the pack overlay behind
/// each — every time a roster moves, to arrive at the same answers.
///
/// [`ResolvedContext::inherited_surface_admits`]: crate::model::ResolvedContext::inherited_surface_admits
fn roster_axis_of(environment: &DocumentEnvironment) -> u64 {
    crate::model::assembly::roster_axis(&environment.definition, &environment.inherited_surfaces)
}

fn promotion_key(environment: &DocumentEnvironment) -> PromotionKey {
    (
        environment.id().to_owned(),
        environment.identity.generation,
        roster_axis_of(environment),
    )
}

/// Every [`PromotionKey`] whose un-overlaid generation has been promoted
/// to a `&'static` view. The value is a leaked *clone of the generation
/// handle*, not a second assembly, so the `&'static` and the `Arc` name
/// one allocation and cannot drift apart.
static LEAKED_GENERATIONS: OnceLock<Mutex<FxHashMap<PromotionKey, &'static ContextRegistry>>> =
    OnceLock::new();

/// The un-overlaid, default-keyed generation for `name` as a `&'static`.
///
/// The analogue of [`crate::cache::registry_for_profile`]'s promotion,
/// but not id-keyed the way that one is: the environment axis is not the
/// closed set the profile axis was. A pack declaring an `environment`
/// block registers, a reload re-registers, and an `include from` roster
/// moves on its own axis without touching any environment — so an
/// id-keyed promotion would serve pre-reload placements, detection facts
/// and inherited availability until restart.
///
/// The key is therefore the whole of what an un-overlaid assembly
/// answers under: [`crate::model::assembly`]'s generation key minus the
/// keyed versions and the overlay, which are fixed here. Every axis only
/// moves on a real change, so the promotion still leaks a clone of the
/// generation's `Arc` — eight bytes — never a copy of the assembly.
///
/// This is what lets the LSP providers keep their `&'static` registry
/// ergonomics while their *ingress* moves to the environment model: the
/// store behind [`ContextRegistry::commands`] is the very `Arc` the old
/// `(profile, overlay)` cache owns, so `static_context_for(name).commands()`
/// is the same allocation `registry_for_dialect(name)` returned.
#[must_use]
pub fn static_context_for(name: &str) -> &'static ContextRegistry {
    let environment = resolve_environment(name);
    let key = promotion_key(&environment);
    let leaked = LEAKED_GENERATIONS.get_or_init(|| Mutex::new(FxHashMap::default()));
    if let Some(view) = leaked
        .lock()
        .expect("generation leak map mutex")
        .get(&key)
        .copied()
    {
        return view;
    }
    // Assembled outside the lock; a racing thread's promotion wins and ours
    // drops, exactly as the old registry promotion resolves the same race.
    let handle = environment.default_context_registry();
    let mut guard = leaked.lock().expect("generation leak map mutex");
    if let Some(view) = guard.get(&key).copied() {
        return view;
    }
    let leaked_handle: &'static Arc<ContextRegistry> = Box::leak(Box::new(handle));
    guard.insert(key, leaked_handle);
    leaked_handle
}

/// [`static_context_for`] keyed by an already-resolved profile — the
/// `&'static` twin of [`context_for_profile`].
#[must_use]
pub fn static_context_for_profile(profile: &DialectProfile) -> &'static ContextRegistry {
    type ProfilePromotionKey = (PromotionKey, DialectProfileKey);
    static PROFILES: OnceLock<Mutex<FxHashMap<ProfilePromotionKey, &'static ContextRegistry>>> =
        OnceLock::new();
    let environment = resolve_environment(profile.name);
    let generation = promotion_key(&environment);
    let key = (generation.clone(), profile.cache_key());
    let cache = PROFILES.get_or_init(Default::default);
    if let Some(context) = cache
        .lock()
        .expect("static profile context mutex")
        .get(&key)
    {
        return context;
    }
    let handle = context_for_profile_in(profile, &environment, generation);
    let mut profiles = cache.lock().expect("static profile context mutex");
    profiles
        .entry(key)
        .or_insert_with(|| Box::leak(Box::new(handle)))
}

/// The context a **document** of `name` is assisted under: the un-overlaid
/// generation's [`ResolvedContext`].
///
/// This is what an availability, option, floor, or subcommand question
/// about a *document* is asked of. **This collapses onto
/// `static_context_for(name).context()`**: the two differ for
/// exactly one environment, `tk`, whose additive `TK` bit would otherwise
/// be injected over the derivation here; the ambient Tk placement derives it, so
/// there is one context per generation and this face is a borrow of it —
/// no second leak map, no second value that could drift.
#[must_use]
pub fn static_document_context_for(name: &str) -> &'static ResolvedContext {
    static_context_for(name).context()
}

/// [`static_document_context_for`] keyed by an already-resolved profile.
#[must_use]
pub fn static_document_context_for_profile(profile: &DialectProfile) -> &'static ResolvedContext {
    static_context_for_profile(profile).context()
}

/// The fixed iRules generation — the environment-model face of the old
/// `DialectProfile::irules()` handle for the hardcoded iRules lookups.
#[must_use]
pub fn irules_context() -> Arc<ContextRegistry> {
    resolve_environment("f5-irules").default_context_registry()
}

#[cfg(test)]
mod tests {

    use super::*;

    /// A language id names an environment by its canonical id, its contributed
    /// editor identity, or a selecting spelling — and never by a plain alias.
    #[test]
    fn a_language_id_is_an_identity_or_a_selecting_spelling_never_an_alias() {
        let selects =
            |language_id: &str| resolve_language_id(language_id).map(|e| e.id().to_owned());
        for (language_id, environment) in [
            ("jim", "jim"),
            ("tcl-jim", "jim"),
            ("tcl-irule", "f5-irules"),
            ("f5-irules", "f5-irules"),
            ("tcl90", "tcl9.0"),
            ("tcl-xilinx", "xilinx-eda-tcl"),
            ("tk", "tk"),
            ("tcl-apl", "f5-iapps"),
            ("tcl-bpf", "bpf"),
            ("tcl-libero", "microchip-libero-eda-tcl"),
            ("tcl-spec", "spectcl"),
        ] {
            assert_eq!(
                selects(language_id).as_deref(),
                Some(environment),
                "{language_id}"
            );
        }
        for alias in ["irules", "vivado", "jimsh", "wish", "plaintext", ""] {
            assert_eq!(selects(alias), None, "`{alias}` is not a language id");
        }
    }

    /// The VM's pin and the point must name the same release. `tk` had them
    /// split — its profile grammar and core said 8.6 while
    /// `vm_runtime_version` still said 9.0 — so a document analysed as 8.6
    /// executed under Tcl 9 semantics in the VM and the debugger. Where an
    /// environment's point names a Tcl release, the profile the VM is
    /// pinned from must carry it.
    #[test]
    fn the_vm_pin_agrees_with_the_point() {
        let mut split = Vec::new();
        for profile in DialectProfile::all().iter().chain([DialectProfile::tk()]) {
            let environment = resolve_environment(profile.name);
            let Some(release) = environment.point().and_then(DialectPoint::tcl_version) else {
                continue;
            };
            if profile.vm_runtime_version != release {
                split.push(format!(
                    "{}: vm pin {:?} vs point {release:?}",
                    profile.name, profile.vm_runtime_version
                ));
            }
        }
        assert!(
            split.is_empty(),
            "vm pin disagrees with the point:\n  {}",
            split.join("\n  ")
        );
    }

    /// The runtime base the semantic handle reads is now derived from the
    /// environment's point (`EnvironmentId::runtime_version`), not looked up
    /// on the catalogue row. For every catalogue dialect the two must be one
    /// answer, or the point-derived base would silently move the
    /// guarded-intrinsic semantics of a dialect whose row says otherwise.
    #[test]
    fn the_point_names_the_catalogue_runtime_base() {
        let mut disagreements = Vec::new();
        for profile in DialectProfile::all() {
            let environment = resolve_environment(profile.name);
            assert!(
                !environment.is_lenient(),
                "{} has no environment",
                profile.name
            );
            let from_point = environment.point().and_then(DialectPoint::tcl_version);
            if from_point != profile.runtime_version() {
                disagreements.push(format!(
                    "{}: point {:?} (core {:?}) vs catalogue runtime base {:?}",
                    profile.name,
                    from_point,
                    environment.point().map(DialectPoint::release),
                    profile.runtime_version()
                ));
            }
        }
        assert!(
            disagreements.is_empty(),
            "point-derived runtime base disagrees with the catalogue row:\n  {}",
            disagreements.join("\n  ")
        );
        // `tk` has no catalogue row `find` admits; its point is its 8.6 core.
        assert_eq!(
            resolve_environment("tk")
                .point()
                .and_then(DialectPoint::tcl_version),
            Some(tcl_dialect::TclVersion::V8_6)
        );
        // A non-Tcl family has no rung on the Tcl ladder.
        assert_eq!(
            resolve_environment("jim")
                .point()
                .and_then(DialectPoint::tcl_version),
            None
        );
    }

    #[test]
    fn names_resolve_as_the_old_ingress_did() {
        for (name, profile) in [
            ("tcl8.6", "tcl8.6"),
            ("f5-irules", "f5-irules"),
            ("irules", "f5-irules"),
            ("tcl-irule", "f5-irules"),
            ("f5-iapps", "f5-iapps"),
            ("xilinx-eda-tcl", "xilinx-eda-tcl"),
        ] {
            let environment = resolve_environment(name);
            assert_eq!(environment.id(), profile, "{name}");
            assert_eq!(environment.analyser_profile().name, profile, "{name}");
            assert_eq!(environment.unit_profile().name, profile, "{name}");
            assert!(!environment.is_tk(), "{name}");
        }
        for name in ["", "tcl", "no-such-dialect"] {
            let environment = resolve_environment(name);
            assert_eq!(environment.id(), "tcl", "{name}");
            assert!(environment.analyser_profile().is_fallback(), "{name}");
            assert!(environment.unit_profile().is_fallback(), "{name}");
            assert!(!environment.is_tk(), "{name}");
        }
        let tk = resolve_environment("tk");
        assert!(tk.is_tk());
        assert!(tk.analyser_profile().is_fallback());
        assert_eq!(tk.unit_profile().name, "tk");
    }

    /// The validator half: only declared names pass, and the lenient
    /// fallback of [`resolve_environment`] is *not* mistaken for one.
    #[test]
    fn the_validator_accepts_exactly_the_declared_names() {
        for name in ["tcl", "tcl8.6", "tk", "wish", "irules", "tcl-irule", "bpf"] {
            assert!(is_known_environment_name(name), "{name}");
            assert!(resolve_known_environment(name).is_some(), "{name}");
        }
        for name in ["", "no-such-dialect", "TCL8.6", "tcl8.7"] {
            assert!(!is_known_environment_name(name), "{name}");
            assert!(resolve_known_environment(name).is_none(), "{name}");
            // …but the lenient resolver still answers, as it always has.
            assert_eq!(resolve_environment(name).id(), "tcl", "{name}");
        }
    }

    /// Unit profiles preserve catalogue aliases, additive Tk and the unknown sink.
    #[test]
    fn unit_profile_reproduces_the_old_lsp_ingress() {
        fn old(name: &str) -> &'static DialectProfile {
            // This fixture states the catalogue/Tk/fallback projection explicitly.
            DialectProfile::find(name)
                .or_else(|| (name == "tk").then(DialectProfile::tk))
                .unwrap_or_else(DialectProfile::plain_tcl)
        }
        for profile in DialectProfile::all() {
            assert!(
                std::ptr::eq(
                    resolve_environment(profile.name).unit_profile(),
                    old(profile.name)
                ),
                "{}",
                profile.name
            );
            for &alias in profile.aliases {
                assert!(
                    std::ptr::eq(resolve_environment(alias).unit_profile(), old(alias)),
                    "{alias}"
                );
            }
        }
        for name in ["tk", "", "tcl", "no-such-dialect"] {
            assert!(
                std::ptr::eq(resolve_environment(name).unit_profile(), old(name)),
                "{name}"
            );
        }
    }

    /// The **document mask** the LSP's availability queries answer under
    /// equals the mask derived for every profile an ingress can produce —
    /// the catalogue, the additive `tk`, and the permissive sink every
    /// unknown name lands on.
    ///
    /// This holds *by derivation* for every environment, `tk` included: the
    /// ambient Tk placement produces it directly, so the generation's own
    /// context *is* the document context.
    #[test]
    fn the_document_point_matches_the_threaded_profile() {
        crate::install(&[]).expect("empty generation test surface set installs");
        let names: Vec<&str> = DialectProfile::all()
            .iter()
            .map(|profile| profile.name)
            .chain(["tk", "wish", "tcl", "", "no-such-dialect", "irules"])
            .collect();
        for name in names {
            let environment = resolve_environment(name);
            assert!(
                crate::model::surface::points_answer_alike(
                    &environment.document_authoring_scope().query(),
                    &environment.unit_profile().surface_query()
                ),
                "{name}"
            );
            assert!(
                crate::model::surface::points_answer_alike(
                    &environment.document_context().authoring_query(),
                    &environment.unit_profile().surface_query()
                ),
                "{name} context"
            );
            // One value, not two: no injected mask over the derivation.
            assert_eq!(
                environment.document_context().authoring_query(),
                environment
                    .default_context_registry()
                    .context()
                    .authoring_query(),
                "{name} derivation"
            );
        }
        // The `TK` bit is *derived*, from the `tk` environment's ambient
        // Tk placement.
        let tk = resolve_environment("tk");
        let tk_context = tk.default_context_registry();
        assert!(tk_context.context().authoring_query().carries("Tk"));
        assert!(tk_context.context().placement_is_ambient("Tk"));
        // …and no plain-Tcl environment gains it from the lenient hosted
        // rule: *hosting* Tk is not *shipping* it.
        for plain in ["tcl", "tcl8.6", "tcl9.0"] {
            let environment = resolve_environment(plain);
            let generation = environment.default_context_registry();
            let context = generation.context();
            assert!(!context.authoring_query().carries("Tk"), "{plain}");
            assert!(context.can_host_package("Tk"), "{plain}");
            assert!(!context.placement_is_ambient("Tk"), "{plain}");
        }
    }

    /// Declared catalogue names, aliases and editor ingress spellings resolve.
    #[test]
    fn the_validator_accepts_every_retired_validators_name() {
        for profile in DialectProfile::all() {
            assert!(is_known_environment_name(profile.name), "{}", profile.name);
            for &alias in profile.aliases {
                assert!(is_known_environment_name(alias), "{alias}");
            }
        }
        for name in [
            "bpf",
            "tcl8.4",
            "tcl8.5",
            "tcl8.6",
            "tcl9.0",
            "tcl9.1",
            "f5-irules",
            "irules",
            "tcl-irule",
            "f5-iapps",
            "tk",
            "expect",
            "f5-tmsh",
            "f5-bigip",
            "spectcl",
            "tcl-spec",
            "tclspec",
        ] {
            assert!(is_known_environment_name(name), "{name}");
        }
    }

    #[test]
    fn context_registries_carry_the_expected_stores() {
        crate::install(&[]).expect("empty generation test surface set installs");
        let environment = resolve_environment("tcl8.5");
        let generation = environment.default_context_registry();
        assert_eq!(
            generation.context().environment.id.as_str(),
            "tcl8.5",
            "the generation answers under the resolved environment"
        );
    }

    /// A pack overlay nothing installed is an error the caller sees, not the
    /// plain generation under another name. Overlay `0` is no overlay and is
    /// the plain generation; the installed half of the door is
    /// `pack_overlays_thread_through_the_generation_door`'s.
    #[test]
    fn an_uninstalled_overlay_is_an_error_not_the_plain_generation() {
        const OVERLAY: u64 = 0x0DEA_DBEE;
        crate::install(&[]).expect("empty generation test surface set installs");
        let environment = resolve_environment("tcl8.5");
        let keyed = KeyedVersions::default();
        assert_eq!(
            environment.context_registry(&keyed, OVERLAY).err(),
            Some(OverlayMiss {
                environment: "tcl8.5".to_owned(),
                overlay: OVERLAY,
            }),
            "nothing installed the overlay"
        );
        // A miss leaves nothing behind: the same key misses again.
        assert!(environment.context_registry(&keyed, OVERLAY).is_err());

        let plain = environment.plain_context_registry(&keyed);
        let unoverlaid = environment
            .context_registry(&keyed, 0)
            .expect("no overlay never misses");
        assert!(Arc::ptr_eq(unoverlaid.commands(), plain.commands()));
    }
}

/// Profiles projected from a point, interned once per environment identity
/// and exact execution point so the `&'static` interop holds without collapsing
/// releases or builds that share a name. Bounded by the
/// number of distinct environments a process resolves.
static PROJECTED_PROFILES: OnceLock<
    Mutex<FxHashMap<(EnvironmentIdentity, DialectPoint), &'static DialectProfile>>,
> = OnceLock::new();

fn projected_profile(env: &DocumentEnvironment, point: DialectPoint) -> &'static DialectProfile {
    let cell = PROJECTED_PROFILES.get_or_init(|| Mutex::new(FxHashMap::default()));
    let mut map = cell.lock().expect("projected-profile mutex poisoned");
    let key = (env.identity.clone(), point);
    if let Some(profile) = map.get(&key) {
        return profile;
    }
    let leak = |s: &str| -> &'static str { Box::leak(s.to_owned().into_boxed_str()) };
    let definition = &env.definition;
    let aliases: Vec<&'static str> = definition.aliases.iter().map(|a| leak(a)).collect();
    let profile = DialectProfile::projected_from_point(
        leak(definition.id.as_str()),
        Box::leak(aliases.into_boxed_slice()),
        leak(&definition.display_name),
        point,
    )
    .intern();
    map.insert(key, profile);
    profile
}

/// The property the whole dialect layer rests on: for every environment
/// with a Tcl ladder, the grammar the ingress hands a unit, the grammar the
/// analyser lexes under, and the grammar codegen resolves from the
/// document's name are **one value**. This is the test that would have
/// caught a `jim` document compiling as Tcl 9.0, and `tk` lexing as 9.x
/// while compiling as 8.6.
#[cfg(test)]
mod point_agreement_tests {
    use super::*;
    use tcl_dialect::model::EnvironmentRegistry;

    #[test]
    fn every_route_to_a_documents_grammar_agrees() {
        for definition in EnvironmentRegistry::compiled().definitions() {
            let id = definition.id.as_str();
            let env = resolve_environment(id);
            let Some(point) = env.point() else {
                assert_eq!(
                    id, "f5-bigip",
                    "{id}: only the config dialect has no ladder"
                );
                continue;
            };
            let central = tcl_dialect::grammar_of_dialect_name(Some(id));
            assert_eq!(
                env.grammar(),
                point.grammar(),
                "{id}: grammar() is the point's"
            );
            assert_eq!(
                env.grammar(),
                central,
                "{id}: name resolution reaches the same point"
            );
            assert_eq!(
                env.unit_profile().grammar,
                central,
                "{id}: the unit is built under the grammar codegen will resolve"
            );
            if id == "tk" {
                assert!(std::ptr::eq(
                    env.analyser_profile(),
                    DialectProfile::plain_tcl()
                ));
            } else {
                assert_eq!(
                    env.analyser_profile().grammar,
                    central,
                    "{id}: analyser profile"
                );
                assert_eq!(
                    env.unit_profile().name,
                    id,
                    "{id}: the profile carries its own name"
                );
            }
        }
    }

    /// `jim` end to end through the ingress: the profile every layer is handed
    /// is Jim's, under Jim's name, for the canonical id and every alias.
    #[test]
    fn jim_is_handed_a_jim_profile() {
        use tcl_dialect::{ListParse, NumberSyntax};
        for spelling in ["jim", "jimsh", "jimtcl"] {
            let env = resolve_environment(spelling);
            let profile = env.unit_profile();
            assert_eq!(profile.name, "jim", "{spelling}");
            assert_eq!(profile.grammar.list_parse, ListParse::Lenient, "{spelling}");
            assert_eq!(profile.grammar.numbers, NumberSyntax::Jim080, "{spelling}");
            assert!(
                std::ptr::eq(profile, resolve_environment("jim").unit_profile()),
                "{spelling}: one interned profile per identity"
            );
        }
    }
}

#[cfg(test)]
mod explicit_profile_snapshot_tests {
    use super::*;
    use tcl_dialect::model::{BuildProfileId, Release};

    #[test]
    fn explicit_same_name_profiles_keep_their_point_and_registry_policies() {
        crate::install(&[]).expect("empty generation test surface set installs");
        for point in [
            DialectPoint::canonical(Release::JIM_0_80),
            DialectPoint::canonical(Release::JIM_0_84),
            DialectPoint::new(Release::JIM_0_84, BuildProfileId::Unknown),
        ] {
            let profile = DialectProfile::projected_from_point("jim", &[], "Jim", point);
            let arc = context_for_profile(&profile);
            let static_view = static_context_for_profile(&profile);
            assert_eq!(arc.context().environment.point(), Some(point));
            assert_eq!(
                static_document_context_for_profile(&profile)
                    .environment
                    .point(),
                Some(point)
            );
            assert_eq!(
                arc.commands().profile().unwrap().cache_key(),
                profile.cache_key()
            );
            assert!(std::ptr::eq(arc.as_ref(), static_view));
        }
        let mut profile = resolve_environment("jim").unit_profile().clone();
        profile.grammar.numbers = tcl_dialect::NumberSyntax::Tcl90;
        let changed = context_for_profile(&profile);
        assert_eq!(
            changed.commands().profile().unwrap().grammar,
            profile.grammar
        );
        assert!(!Arc::ptr_eq(
            &changed,
            &resolve_environment("jim").default_context_registry()
        ));
    }

    #[test]
    fn canonical_profile_contexts_retain_the_shared_allocation() {
        crate::install(&[]).expect("empty generation test surface set installs");
        let profile = DialectProfile::find("tcl8.6").unwrap();
        assert!(Arc::ptr_eq(
            &context_for_profile(profile),
            &resolve_environment(profile.name).default_context_registry()
        ));
    }
}

#[cfg(test)]
mod held_environment_observation_tests {
    use super::*;

    #[test]
    fn checked_resolution_retains_one_actual_registry_definition_and_identity() {
        let compiled = EnvironmentRegistry::compiled();
        let tcl = compiled.resolve("tcl").unwrap();
        let tk = compiled.resolve("tk").unwrap();
        let before = EnvironmentRegistry::new(vec![(*tcl).clone(), (*tk).clone()], 41).unwrap();
        let after = EnvironmentRegistry::new(vec![(*tcl).clone()], 42).unwrap();
        let held = resolve_known_environment_in(&before, "wish").unwrap();
        assert!(Arc::ptr_eq(
            &held.definition,
            &before.resolve("tk").unwrap()
        ));
        assert_eq!(held.identity.generation, 41);
        assert!(resolve_known_environment_in(&after, "wish").is_none());
        assert_eq!(held.id(), "tk");
        assert_eq!(held.identity.generation, 41);
        assert!(resolve_known_environment_in(&before, "unknown").is_none());
    }

    #[test]
    fn profile_arc_and_static_paths_share_one_held_generation_recipe() {
        crate::install(&[]).expect("empty generation test surface set installs");
        let environment = resolve_environment("jim");
        let profile = environment.unit_profile();
        let generation = promotion_key(&environment);
        let first = context_for_profile_in(profile, &environment, generation.clone());
        let second = context_for_profile_in(profile, &environment, generation);
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(
            first.commands().profile().unwrap().cache_key(),
            profile.cache_key()
        );
        assert_eq!(first.context().environment.point(), environment.point());
    }
}
