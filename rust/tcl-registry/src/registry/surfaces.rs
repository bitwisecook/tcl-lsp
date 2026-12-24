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

//! The surfaces a registry is built from, and the set a process installs.
//!
//! A [`Surface`] is one authored group of command specs with the facts that
//! say how a registry places it. The core names no surface: an entry point
//! [`install`]s its list once, and every default build, layer load and
//! cross-dialect index reads that set
//! (`docs/design/registry/registry-split/01-surface-input.md`).

use std::sync::OnceLock;

use rustc_hash::FxHashMap;
use tcl_dialect::model::{Family, SpecProvider, SurfaceLayer};

use super::lookup::AllDialectCommandNames;
use crate::clause_grammar::ClauseGrammarSpec;
use crate::clause_shape::{ClauseShapeChecker, ClauseShapeError};
use crate::definer::DefinitionBodyGrammar;
use crate::hooks::{ConstFoldFn, VersionedConstFoldFn};
use crate::hover::OptionValueHook;
use crate::literal_validation::LiteralArgumentValidator;
use crate::pack_hooks::TaintSinkGateFn;
use crate::source_navigation::StaticDisplayRecipe;
use crate::spec::{
    ArgRoleResolver, CommandPrefixResolver, CommandSpec, ConstraintsHook, ContextGate,
    ScriptTimingResolver,
};
use crate::state_transition::StateTransitionResolver;
use crate::taint::TaintColour;
use crate::traits::Traits;
use crate::value_transfer::{DeclaredStructure, EvalRoute};

/// One authored group of command specs and how a registry places it.
///
/// Declared as a `static`: its [`SpecCell`] builds the specs on first use and
/// leaks them once, so every registry and index shares one copy.
#[derive(Debug)]
pub struct Surface {
    /// The provenance key: the `commands/<id>/` directory, or the pack name.
    pub id: &'static str,
    /// Author-facing name.
    pub label: &'static str,
    /// One line saying what the surface holds.
    pub blurb: &'static str,
    /// The repository directory the specs are authored in.
    pub source_dir: &'static str,
    /// Where the specs come from.
    pub specs: SpecSource,
    /// Which registries load it.
    pub placement: Placement,
    /// Filtered layers over the same specs.
    pub views: &'static [SurfaceView],
    /// The surface's hook registrations.
    pub hooks: &'static HookTable,
    /// The member grammar of a document whose layer this surface is.
    pub document_grammar: Option<&'static DefinitionBodyGrammar>,
    /// Whether [`CommandRegistry::known_in_any_dialect`] counts its names.
    ///
    /// [`CommandRegistry::known_in_any_dialect`]: super::CommandRegistry::known_in_any_dialect
    pub in_universe: bool,
    /// Registrations outside the registry the surface needs, such as a
    /// family's inherited-surface roster in the dialect model. Run once by
    /// the first [`install`] of a list that holds the surface, before that
    /// install returns.
    pub on_install: Option<fn()>,
    /// The built specs.
    pub cell: SpecCell,
}

/// Where a surface's specs come from.
#[derive(Debug, Clone, Copy)]
pub enum SpecSource {
    /// Shipped Rust, built once and leaked.
    Built(fn() -> Vec<CommandSpec>),
    /// Specs a crate above the registry produced at run time.
    Registered(fn() -> Vec<&'static CommandSpec>),
}

/// Which registries load a surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// Every default build.
    Base,
    /// Every default build, which also counts `layer` as loaded.
    BaseLayer(SurfaceLayer),
    /// A registry whose profile's base layers name a layer with this
    /// layer's provider.
    Layer(SurfaceLayer),
    /// A core family's own commands: never in a default build, and in a
    /// registry assembled for a document whose environment has a core family,
    /// the specs with a core row for that family.
    Family,
}

/// A layer over a subset of its surface's specs.
#[derive(Debug)]
pub struct SurfaceView {
    /// The layer the view answers.
    pub layer: SurfaceLayer,
    /// Which of the surface's specs the view keeps.
    pub filter: fn(&CommandSpec) -> bool,
    /// The kept specs.
    pub cell: SpecCell,
}

/// A surface's native implementations, by the id a pack names them with.
///
/// One slice per `-native ID` family, keyed by the full `SCOPE::FIELD` id
/// (`docs/design/compiler/value-evaluation.md` § *`-native ID`, and the
/// per-family catalogues*), and the few native-compiler and display facts
/// generic core modules ask the surface for. A shipped Rust spec holds its
/// function pointers directly and never goes through the table; the `SpecTcl`
/// loader resolves `-native ID` through [`SurfaceSet::native_hook`].
#[derive(Debug)]
pub struct HookTable {
    /// `arg_role_resolver -native ID`.
    pub arg_role_resolver: &'static [(&'static str, ArgRoleResolver)],
    /// `command_prefix_resolver -native ID`.
    pub command_prefix_resolver: &'static [(&'static str, CommandPrefixResolver)],
    /// `script_timing_resolver -native ID`.
    pub script_timing_resolver: &'static [(&'static str, ScriptTimingResolver)],
    /// `const_fold -native ID`.
    pub const_fold: &'static [(&'static str, ConstFoldFn)],
    /// `const_fold_versioned -native ID`.
    pub const_fold_versioned: &'static [(&'static str, VersionedConstFoldFn)],
    /// `taint_sink_gate -native ID`.
    pub taint_sink_gate: &'static [(&'static str, TaintSinkGateFn)],
    /// `context_gate -native ID`.
    pub context_gate: &'static [(&'static str, ContextGate)],
    /// `literal_argument_validator -native ID`.
    pub literal_argument_validator: &'static [(&'static str, LiteralArgumentValidator)],
    /// `clause_shape_check -native ID`.
    pub clause_shape_check: &'static [(&'static str, ClauseShapeChecker)],
    /// Option-arity `-native ID`.
    pub option_arity: &'static [(&'static str, OptionValueHook)],
    /// `constraints -native ID`.
    pub constraints: &'static [(&'static str, ConstraintsHook)],
    /// `state_transitions { resolver -native ID }`.
    pub state_transition_resolver: &'static [(&'static str, StateTransitionResolver)],
    /// `semantics -native ID`: a shipped structural plan.
    pub semantics: &'static [(&'static str, DeclaredStructure)],
    /// `evaluate -native ID`: a shipped evaluator whose route the entry names.
    pub evaluate: &'static [(&'static str, EvalRoute)],
    /// `facts -native ID`: checked, not stored, so only the ids are kept.
    pub facts: &'static [(&'static str, ())],
    /// `definition_body NAME`: the definer grammars a pack may name instead
    /// of spelling one out, by the name it writes (`tcloo`, `snit`, `itcl`).
    pub definition_body: &'static [(&'static str, &'static DefinitionBodyGrammar)],
    /// Private implementation namespaces declared by this surface.
    pub private_namespaces: &'static [crate::private_tcl_namespaces::PrivateTclNamespace],
    /// The native Jim core's info operand table, independent of script forms.
    pub native_jim_info: &'static [(
        &'static str,
        &'static crate::native_jim_info::NativeJimInfoMemberTable,
    )],
    /// Stock Jim source class recipe, when supplied by the installed surface.
    pub jim_class_recipe: Option<&'static crate::definer::SourceJimClassRecipeData>,
    /// Channel-driver option rows declared by this surface.
    pub channel_options: &'static [crate::channel_options::ChannelOption],
    /// Callback protocols supplied by a command surface.
    pub channel_protocols: &'static [(
        crate::channel_protocols::ChannelCallbackProtocol,
        &'static [crate::channel_protocols::ChannelMethod],
        crate::AppendedArity,
    )],
    /// Literal body of the Tcl info functions report on an open command table.
    pub info_functions_script: Option<&'static [u8]>,
    /// Fixed arity facts for the explicitly authored Tcl 8.4 function simulation.
    pub authored_fixed_math_arity: Option<fn(&str) -> Option<usize>>,
    /// Version trains and source evidence for an installed Tcllib package.
    pub library: Option<&'static crate::model::TcllibModule>,
    /// The clause grammar the native `try` compiler
    /// ([`NativeCompilationGrammar::Try`]) walks.
    ///
    /// [`NativeCompilationGrammar::Try`]: crate::native_compilation::NativeCompilationGrammar::Try
    pub try_clauses: Option<&'static ClauseGrammarSpec>,
    /// The clause checks of the native `if` compiler
    /// ([`NativeCompilationGrammar::Conditional`]) and its BPF projection.
    ///
    /// [`NativeCompilationGrammar::Conditional`]: crate::native_compilation::NativeCompilationGrammar::Conditional
    pub conditional: Option<&'static ConditionalClauseHooks>,
    /// Implementations of direct evaluator routes owned by a surface.
    pub native_transfer: Option<crate::value_transfer::NativeTransferLookup>,
    /// Authored iRules event, profile and command policy rows.
    pub irules: Option<&'static crate::irules_policy::IrulesRows>,
    /// The rows of the cross-editor static source display.
    pub static_display: Option<&'static StaticDisplayRecipe>,
}

impl HookTable {
    /// The table with no registrations.
    pub const EMPTY: Self = Self {
        arg_role_resolver: &[],
        command_prefix_resolver: &[],
        script_timing_resolver: &[],
        const_fold: &[],
        const_fold_versioned: &[],
        taint_sink_gate: &[],
        context_gate: &[],
        literal_argument_validator: &[],
        clause_shape_check: &[],
        option_arity: &[],
        constraints: &[],
        state_transition_resolver: &[],
        semantics: &[],
        evaluate: &[],
        facts: &[],
        definition_body: &[],
        private_namespaces: &[],
        native_jim_info: &[],
        jim_class_recipe: None,
        channel_options: &[],
        channel_protocols: &[],
        info_functions_script: None,
        authored_fixed_math_arity: None,
        library: None,
        try_clauses: None,
        conditional: None,
        native_transfer: None,
        irules: None,
        static_display: None,
    };
}

/// One `-native ID` family of a [`HookTable`]: `|table| table.const_fold`.
pub type HookFamilyRows<T> = fn(&HookTable) -> &'static [(&'static str, T)];

/// Each body of a conditional chain with the condition that selects it.
pub type ConditionBodies = Vec<(Option<usize>, usize)>;

/// `TclCompileIfCmd`'s clause checks over literal arguments (the words after
/// `if`), and the condition/body pairs BPF-Tcl's conditional reads.
#[derive(Debug, Clone, Copy)]
pub struct ConditionalClauseHooks {
    /// The first clause defect, or `None` for a well-formed chain.
    pub shape_error: fn(&[&str]) -> Option<ClauseShapeError>,
    /// The C 8.4 compiler's message for that defect, from the decoded
    /// arguments, the written command head and each argument's source
    /// spelling.
    pub compile_message: fn(&[&str], &str, &[&str]) -> Option<String>,
    /// Each body with the condition that selects it (`None` for the final
    /// body), or `None` for a malformed chain.
    pub condition_bodies: fn(&[&str]) -> Option<ConditionBodies>,
}

/// The once-built specs of a surface or view.
#[derive(Debug, Default)]
pub struct SpecCell(OnceLock<&'static [&'static CommandSpec]>);

impl SpecCell {
    /// An unbuilt cell.
    #[must_use]
    pub const fn new() -> Self {
        Self(OnceLock::new())
    }
}

impl Surface {
    /// The surface's specs, built on first use.
    #[must_use]
    pub fn specs(&'static self) -> &'static [&'static CommandSpec] {
        self.cell.0.get_or_init(|| match self.specs {
            SpecSource::Built(build) => {
                let specs: &'static [CommandSpec] = Vec::leak(build());
                Vec::leak(specs.iter().collect())
            }
            SpecSource::Registered(produce) => Vec::leak(
                produce()
                    .into_iter()
                    .map(crate::native_procedure::attach_builtin_core_definition)
                    .collect(),
            ),
        })
    }

    /// The specs this surface brings to `layer`, when it claims it.
    ///
    /// A layer is claimed by provider, so a core layer at any release of the
    /// family matches.
    #[must_use]
    pub fn specs_for_layer(
        &'static self,
        layer: SurfaceLayer,
    ) -> Option<&'static [&'static CommandSpec]> {
        let provider = layer.provider();
        match self.placement {
            Placement::Layer(own) | Placement::BaseLayer(own) if own.provider() == provider => {
                return Some(self.specs());
            }
            _ => {}
        }
        self.views
            .iter()
            .find(|view| view.layer.provider() == provider)
            .map(|view| {
                *view.cell.0.get_or_init(|| {
                    Vec::leak(
                        self.specs()
                            .iter()
                            .copied()
                            .filter(|spec| (view.filter)(spec))
                            .collect(),
                    )
                })
            })
    }

    /// Whether every default build loads this surface.
    #[must_use]
    pub const fn is_base(&self) -> bool {
        matches!(self.placement, Placement::Base | Placement::BaseLayer(_))
    }

    /// Whether the specs are authored as shipped Rust under [`Self::source_dir`].
    #[must_use]
    pub const fn is_built(&self) -> bool {
        matches!(self.specs, SpecSource::Built(_))
    }
}

/// The surfaces a process installed, with the indexes built once over them.
pub struct SurfaceSet {
    surfaces: &'static [&'static Surface],
    universe: OnceLock<AllDialectCommandNames>,
    libraries: OnceLock<FxHashMap<&'static str, &'static crate::model::TcllibModule>>,
    pack_by_identity: OnceLock<FxHashMap<usize, &'static str>>,
    packs_by_name: OnceLock<FxHashMap<&'static str, Vec<&'static str>>>,
    taint_sources: OnceLock<FxHashMap<&'static str, TaintColour>>,
    safe_interp_hidden: OnceLock<Vec<&'static str>>,
    traits_by_name: OnceLock<FxHashMap<&'static str, Traits>>,
    native_ids: OnceLock<crate::native_ids::NativeIndex>,
}

impl std::fmt::Debug for SurfaceSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.surfaces.iter().map(|surface| surface.id))
            .finish()
    }
}

impl SurfaceSet {
    const fn new(surfaces: &'static [&'static Surface]) -> Self {
        Self {
            surfaces,
            universe: OnceLock::new(),
            libraries: OnceLock::new(),
            pack_by_identity: OnceLock::new(),
            packs_by_name: OnceLock::new(),
            taint_sources: OnceLock::new(),
            safe_interp_hidden: OnceLock::new(),
            traits_by_name: OnceLock::new(),
            native_ids: OnceLock::new(),
        }
    }

    /// Every installed surface, in install order.
    #[must_use]
    pub const fn surfaces(&self) -> &'static [&'static Surface] {
        self.surfaces
    }

    /// The package's installed identity and version trains.
    pub(crate) fn library(&self, package: &str) -> Option<&'static crate::model::TcllibModule> {
        self.libraries
            .get_or_init(|| {
                self.surfaces
                    .iter()
                    .filter_map(|surface| surface.hooks.library)
                    .map(|module| (module.package, module))
                    .collect()
            })
            .get(package)
            .copied()
    }

    /// The surfaces every default build loads, in install order.
    #[must_use]
    pub fn base(&self) -> Vec<&'static Surface> {
        self.surfaces
            .iter()
            .copied()
            .filter(|surface| surface.is_base())
            .collect()
    }

    /// The installed surface with this id.
    #[must_use]
    pub fn surface(&self, id: &str) -> Option<&'static Surface> {
        self.surfaces
            .iter()
            .copied()
            .find(|surface| surface.id == id)
    }

    /// The specs of the installed surface `id`.
    ///
    /// # Panics
    ///
    /// When no installed surface has that id.
    #[must_use]
    pub fn specs_of(&self, id: &str) -> &'static [&'static CommandSpec] {
        self.surface(id)
            .unwrap_or_else(|| panic!("the {id} surface is installed"))
            .specs()
    }

    /// The specs of the [`Placement::Family`] surfaces that have a core row
    /// for `family`, in install order.
    #[must_use]
    pub fn family_specs(&self, family: Family) -> Vec<&'static CommandSpec> {
        self.surfaces
            .iter()
            .filter(|surface| surface.placement == Placement::Family)
            .flat_map(|surface| surface.specs())
            .copied()
            .filter(|spec| {
                spec.surface.is_some_and(|rows| {
                    rows.iter()
                        .any(|row| row.provider == SpecProvider::Core(family))
                })
            })
            .collect()
    }

    /// The installed surfaces that contribute to `layer`, in install order.
    pub(crate) fn layers(
        &self,
        layer: SurfaceLayer,
    ) -> impl Iterator<Item = (&'static Surface, &'static [&'static CommandSpec])> + '_ {
        self.surfaces
            .iter()
            .filter_map(move |&surface| Some((surface, surface.specs_for_layer(layer)?)))
    }

    /// The first installed surface that claims `layer`, and the specs it
    /// brings. Use the complete command registry when reading a layer.
    #[must_use]
    pub fn layer(
        &self,
        layer: SurfaceLayer,
    ) -> Option<(&'static Surface, &'static [&'static CommandSpec])> {
        self.layers(layer).next()
    }

    /// The native implementation `id` names in `family`, from the first
    /// installed surface whose hook table registers it.
    #[must_use]
    pub fn native_hook<T: Copy>(&self, id: &str, family: HookFamilyRows<T>) -> Option<T> {
        self.surfaces.iter().find_map(|surface| {
            family(surface.hooks)
                .iter()
                .find(|(key, _)| *key == id)
                .map(|(_, value)| *value)
        })
    }

    /// What `FIELD -native ID` names among the specs of the surfaces authored
    /// in Rust.
    #[must_use]
    pub fn shipped_native(
        &self,
        family: crate::pack_hooks::HookFamily,
        id: &str,
    ) -> crate::native_ids::NativeLookup {
        self.native_ids
            .get_or_init(|| crate::native_ids::NativeIndex::of(self.surfaces))
            .lookup(family, id)
    }

    /// Every id registered in `family`, in install order.
    #[must_use]
    pub fn native_hook_ids<T>(&self, family: HookFamilyRows<T>) -> Vec<&'static str> {
        self.surfaces
            .iter()
            .flat_map(|surface| family(surface.hooks).iter().map(|(id, _)| *id))
            .collect()
    }

    /// The clause grammar the native `try` compiler walks, from the first
    /// installed surface that registers one.
    #[must_use]
    pub fn try_clauses(&self) -> Option<&'static ClauseGrammarSpec> {
        self.surfaces
            .iter()
            .find_map(|surface| surface.hooks.try_clauses)
    }

    /// The native `if` compiler's clause checks, from the first installed
    /// surface that registers them.
    #[must_use]
    pub fn conditional_clauses(&self) -> Option<&'static ConditionalClauseHooks> {
        self.surfaces
            .iter()
            .find_map(|surface| surface.hooks.conditional)
    }

    /// The static source display rows, from the first installed surface that
    /// registers them.
    #[must_use]
    pub fn static_display(&self) -> Option<&'static StaticDisplayRecipe> {
        self.surfaces
            .iter()
            .find_map(|surface| surface.hooks.static_display)
    }

    /// The union of the traits every installed surface's specs declare for
    /// `name` (rooted or not), whatever a registry loaded or the W002
    /// universe counts.
    #[must_use]
    pub fn traits_in_any_surface(&self, name: &str) -> Traits {
        let name = tcl_syntax::naming::unroot_rooted_key(name).unwrap_or(name);
        self.traits_by_name
            .get_or_init(|| {
                let mut index: FxHashMap<&'static str, Traits> = FxHashMap::default();
                for surface in self.surfaces {
                    for spec in surface.specs() {
                        let name =
                            tcl_syntax::naming::unroot_rooted_key(spec.name).unwrap_or(spec.name);
                        *index.entry(name).or_default() |= spec.traits;
                    }
                }
                index
            })
            .get(name)
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn universe(&self) -> &AllDialectCommandNames {
        self.universe.get_or_init(|| {
            let mut names = AllDialectCommandNames::default();
            for surface in self.surfaces.iter().filter(|surface| surface.in_universe) {
                for spec in surface.specs() {
                    names.add(spec);
                }
            }
            names
        })
    }

    /// Which built surface declares each spec, keyed by spec identity: a
    /// name declared in several surfaces resolves to one of them per dialect.
    pub(super) fn pack_by_identity(&self) -> &FxHashMap<usize, &'static str> {
        self.pack_by_identity.get_or_init(|| {
            let mut index = FxHashMap::default();
            for (pack, specs) in self.authored_groups() {
                for spec in specs {
                    index.insert(std::ptr::from_ref(*spec) as usize, pack);
                }
            }
            index
        })
    }

    /// Which built surfaces declare each bare name, in install order.
    pub(super) fn packs_by_name(&self) -> &FxHashMap<&'static str, Vec<&'static str>> {
        self.packs_by_name.get_or_init(|| {
            let mut index: FxHashMap<&'static str, Vec<&'static str>> = FxHashMap::default();
            for (pack, specs) in self.authored_groups() {
                for spec in specs {
                    let name =
                        tcl_syntax::naming::unroot_rooted_key(spec.name).unwrap_or(spec.name);
                    let packs = index.entry(name).or_default();
                    if !packs.contains(&pack) {
                        packs.push(pack);
                    }
                }
            }
            index
        })
    }

    /// Every built surface's specs and each of its views', paired with the
    /// surface id: a view's specs are authored in its surface's directory.
    fn authored_groups(
        &self,
    ) -> impl Iterator<Item = (&'static str, &'static [&'static CommandSpec])> + '_ {
        self.surfaces
            .iter()
            .filter(|surface| surface.is_built())
            .flat_map(|&surface| {
                std::iter::once(surface.specs())
                    .chain(
                        surface
                            .views
                            .iter()
                            .filter_map(move |view| surface.specs_for_layer(view.layer)),
                    )
                    .map(move |specs| (surface.id, specs))
            })
    }

    /// The getter-form taint colour each source command declares, from every
    /// installed surface whatever a registry loaded; the first declaration of
    /// a name wins.
    pub(super) fn taint_sources(&self) -> &FxHashMap<&'static str, TaintColour> {
        self.taint_sources.get_or_init(|| {
            let mut index = FxHashMap::default();
            for surface in self.surfaces {
                for spec in surface.specs() {
                    if let Some(colour) = spec.taint_source {
                        index.entry(spec.name).or_insert(colour);
                    }
                }
            }
            index
        })
    }

    /// Every command a safe interpreter hides, sorted; see
    /// [`crate::safe_interp_hidden_commands`].
    pub(crate) fn safe_interp_hidden(&self) -> &[&'static str] {
        self.safe_interp_hidden.get_or_init(|| {
            let registry = super::CommandRegistry::from_surfaces(&self.base());
            let mut names: Vec<&'static str> = registry
                .commands_with_trait(crate::Traits::SAFE_INTERP_HIDDEN)
                .into_iter()
                .filter_map(|name| registry.get(name).map(|spec| spec.name))
                .collect();
            names.sort_unstable();
            names.dedup();
            names
        })
    }
}

/// A second [`install`] offered a different surface list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallConflict {
    /// The ids of the list already installed.
    pub installed: Vec<&'static str>,
    /// The ids of the list offered.
    pub offered: Vec<&'static str>,
}

impl std::fmt::Display for InstallConflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "a surface set is already installed ({:?}); a process installs one ({:?} offered)",
            self.installed, self.offered
        )
    }
}

impl std::error::Error for InstallConflict {}

static INSTALLED: OnceLock<SurfaceSet> = OnceLock::new();
static INSTALL_HOOKS: OnceLock<()> = OnceLock::new();

fn ids(surfaces: &[&'static Surface]) -> Vec<&'static str> {
    surfaces.iter().map(|surface| surface.id).collect()
}

/// Install the process's surface set. Idempotent for the same list; a
/// different list is an [`InstallConflict`].
///
/// # Errors
///
/// [`InstallConflict`] when a different list is already installed.
pub fn install(
    surfaces: &'static [&'static Surface],
) -> Result<&'static SurfaceSet, InstallConflict> {
    let set = INSTALLED.get_or_init(|| SurfaceSet::new(surfaces));
    let same = set.surfaces.len() == surfaces.len()
        && set
            .surfaces
            .iter()
            .zip(surfaces)
            .all(|(held, offered)| std::ptr::eq(*held, *offered));
    if same {
        INSTALL_HOOKS.get_or_init(|| {
            for hook in set.surfaces.iter().filter_map(|surface| surface.on_install) {
                hook();
            }
        });
        Ok(set)
    } else {
        Err(InstallConflict {
            installed: ids(set.surfaces),
            offered: ids(surfaces),
        })
    }
}

/// The installed surface set, when an entry point has installed one.
#[must_use]
pub fn try_installed() -> Option<&'static SurfaceSet> {
    INSTALLED.get()
}

/// What [`installed`] panics with before any install.
pub const NOT_INSTALLED: &str = "no command surface set is installed: an entry point must call \
     tcl_registry::install (tcl_catalogue::install for the shipped list) before its first \
     registry read; see docs/design/registry/registry-split/01-surface-input.md";

/// The installed surface set.
///
/// # Panics
///
/// When nothing is installed: the entry point has not done its duty.
#[must_use]
pub fn installed() -> &'static SurfaceSet {
    match INSTALLED.get() {
        Some(set) => set,
        None => uninstalled_read(),
    }
}

#[cold]
#[inline(never)]
fn uninstalled_read() -> &'static SurfaceSet {
    panic!("{NOT_INSTALLED}")
}
