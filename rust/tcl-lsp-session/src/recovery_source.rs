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

//! Conditional parser recognition for incomplete documents.

use std::collections::HashSet;
use std::future::Future;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ls_types::{MessageType, Uri};
use tcl_compiler::analyser::{Analyser, AnalysisResult, NonAsciiMode};
use tcl_ide_workspace::package_resolver::{
    PackagePrefer, PackageRequirementAdvice as Requirement, PackageRequirementAdviceKey as Key,
};
use tcl_ide_workspace::workspace_index::WorkspaceIndex;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::{CommandRegistry, model::OverlayMiss};
use tokio::sync::{Mutex, RwLock};

use crate::analyser_inputs::{ResourceAnalyserInputs, StandaloneAnalyserInputs};
use crate::client_sink::ClientSink;
use crate::document_path::DocumentPath as _;
use crate::rt;
use crate::source_inputs::{
    ProviderInventoryResult, ProviderSourceUnavailable, defined_original_commands_from_analysis,
};
use crate::tracked_locks::{TrackedMutex, TrackedRwLock};
use crate::workspace_state::PackageResolver;

/// Database handles and source identity for a single analysis pass.
pub struct SalsaAnalysisCtx<'a> {
    /// Database mutex used to read current analysis inputs.
    pub db: &'a Arc<TrackedMutex<tcl_lsp_db::TclDatabase>>,
    /// The selected document URI.
    pub uri: &'a Uri,
    /// The tracked source input, when the document has one.
    pub file: Option<tcl_lsp_db::SourceFile>,
    /// The analyser configuration selected for the URI.
    pub config: tcl_lsp_db::AnalyserConfig,
    /// The exact document supplied for this pass.
    pub text: &'a str,
    /// The document's resolved dialect profile.
    pub dialect: &'static tcl_dialect::DialectProfile,
}

/// Analysis inputs retained across the completeness gate.
pub struct PreparedCompletenessInput {
    checked_input: Result<Arc<ResolvedAnalysisInput>, OverlayMiss>,
    untracked_analyser: Option<Analyser>,
}

impl PreparedCompletenessInput {
    /// Check the original source image with its actual lexer configuration.
    #[must_use]
    pub fn original_document_is_complete(&self, text: &str) -> bool {
        self.checked_input.as_ref().is_ok_and(|input| {
            tcl_lexer::script_image_is_complete(
                &tcl_lexer::SourceImage::document(text),
                input.lexer_config(),
            ) == Ok(true)
        })
    }

    /// Run the complete untracked document through its prepared analyser.
    pub async fn analyse_untracked(
        self,
        text: &str,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> ControlFlow<bool, Arc<AnalysisResult>> {
        let (Some(analyser), Ok(input)) = (self.untracked_analyser, self.checked_input) else {
            return ControlFlow::Break(true);
        };
        let text = text.to_owned();
        let analysis = rt::spawn_blocking(move || {
            Arc::new(
                analyser
                    .with_resolved_input(input.as_ref().clone())
                    .analyse(&text, dialect.name),
            )
        })
        .await
        .unwrap_or_default();
        ControlFlow::Continue(analysis)
    }
}

/// Diagnostic settings shared by completeness checking and source recovery.
#[derive(Clone, Copy)]
pub struct RecoveryOptions<'a> {
    /// Diagnostic codes disabled for the selected source.
    pub disabled: &'a HashSet<String>,
    /// Additional command names recognised for the selected source.
    pub extra_commands: &'a HashSet<String>,
    /// The selected source's non-ASCII handling.
    pub non_ascii_mode: NonAsciiMode,
}

/// Resolve the same producer used by the subsequent base or recovery walk.
/// An indexed input comes from its actual salsa key; an untracked analyser is
/// retained, including its checked input, rather than rebuilt after the gate.
pub async fn prepare_base_completeness_input(
    ctx: &SalsaAnalysisCtx<'_>,
    options: RecoveryOptions<'_>,
) -> PreparedCompletenessInput {
    let (supplied, packs, resource) = {
        let db = ctx.db.lock().await;
        (
            ctx.file
                .map(|file| tcl_lsp_db::document_analysis_input(&*db, file, ctx.config)),
            ctx.config.spec_pack_key(&*db),
            ResourceAnalyserInputs::from_db_config(ctx.config, &*db),
        )
    };
    if let Some(input) = supplied {
        return PreparedCompletenessInput {
            checked_input: input,
            untracked_analyser: None,
        };
    }
    let mut analyser = StandaloneAnalyserInputs {
        disabled: options.disabled.clone(),
        mode: options.non_ascii_mode,
        extra_commands: options.extra_commands.clone(),
        pack_key: packs,
        resource,
    }
    .into_analyser()
    .with_file_path(
        ctx.uri
            .document_path()
            .map(|path| path.display().to_string()),
    );
    let input = {
        analyser
            .prepare_analysis_input(ctx.dialect.name)
            .map(Arc::new)
    };
    PreparedCompletenessInput {
        checked_input: input,
        untracked_analyser: Some(analyser),
    }
}

/// Workspace and configured provider inputs used to widen recovery recognition.
pub struct RecoveryWorkspace<'a, Capture> {
    /// Shared recognition cache for the caller's chosen lifetime.
    pub cache: &'a Mutex<RecoveryNameCache>,
    /// The registry checked against the document's resolved input.
    pub registry: &'a CommandRegistry,
    /// The current index of workspace declarations.
    pub workspace_index: &'a TrackedRwLock<WorkspaceIndex>,
    /// Package resolver consulted by the provider capture and recognition walk.
    pub package_resolver: &'a RwLock<PackageResolver>,
    /// Starting package preference for the selected document.
    pub prefer: PackagePrefer,
    /// Captures actual provider inputs only when package requirements need them.
    pub capture_sources: Capture,
}

#[derive(Clone, PartialEq, Eq)]
struct SharedRecoveryKey {
    index_generation: u64,
    resolver_revision: u64,
    base: Vec<String>,
}

/// Both a successful provider and a typed refusal belong to the captured
/// source/configuration generation. A caller's input cannot replace either.
type RecoveryProviderSource =
    Result<(Arc<str>, Arc<ResolvedAnalysisInput>), ProviderSourceUnavailable>;

#[derive(Clone, PartialEq, Eq)]
struct RecoveryProviderKey {
    path: PathBuf,
    target: Option<tcl_dialect::TclVersion>,
    source: RecoveryProviderSource,
}

#[derive(Clone, PartialEq, Eq)]
struct RecoveryNameKey {
    shared: SharedRecoveryKey,
    input: ResolvedAnalysisInput,
    requires: Vec<Requirement>,
    providers: Vec<RecoveryProviderKey>,
    commands: Vec<String>,
    incomplete: bool,
}

#[derive(Clone)]
struct RecoveryNames {
    names: Arc<HashSet<String>>,
    /// Recognition candidates are conditional; this is never a complete
    /// command universe or an executable binding receipt.
    incomplete: bool,
}

/// Source-independent workspace labels share an allocation across keystrokes.
/// The package layer additionally retains complete caller and provider inputs,
/// source text, requirements and preference, including unavailable providers.
#[derive(Default)]
pub struct RecoveryNameCache {
    shared: Option<(SharedRecoveryKey, Arc<HashSet<String>>)>,
    widened: Option<(RecoveryNameKey, RecoveryNames)>,
}

/// Analyse an incomplete document using its captured inputs and recognition candidates.
pub async fn compute_recovery_analysis<Capture, Inventory>(
    client: &dyn ClientSink,
    ctx: &SalsaAnalysisCtx<'_>,
    options: RecoveryOptions<'_>,
    recovery: RecoveryWorkspace<'_, Capture>,
    prepared: PreparedCompletenessInput,
) -> ControlFlow<bool, Arc<AnalysisResult>>
where
    Capture: Future<Output = Inventory>,
    Inventory:
        Fn(&Path, Option<tcl_dialect::TclVersion>, &PackageResolver) -> ProviderInventoryResult,
{
    let RecoveryOptions {
        disabled,
        extra_commands: extra,
        non_ascii_mode: mode,
    } = options;
    let PreparedCompletenessInput {
        checked_input,
        untracked_analyser,
    } = prepared;
    let (packs, resource, factories, subclasses) = {
        let db = ctx.db.lock().await;
        (
            ctx.config.spec_pack_key(&*db),
            ResourceAnalyserInputs::from_db_config(ctx.config, &*db),
            ctx.file
                .and_then(|file| file.workspace_class_factories(&*db).clone()),
            ctx.file
                .and_then(|file| file.workspace_subclass_methods(&*db).clone()),
        )
    };
    let path = ctx
        .uri
        .document_path()
        .map(|path| path.display().to_string());
    let analyser = untracked_analyser.unwrap_or_else(|| {
        StandaloneAnalyserInputs {
            disabled: disabled.clone(),
            mode,
            extra_commands: extra.clone(),
            pack_key: packs,
            resource: resource.clone(),
        }
        .into_analyser()
        .with_workspace_class_factories(factories.clone())
        .with_workspace_subclass_methods(subclasses.clone())
        .with_file_path(path.clone())
    });
    let text = ctx.text.to_owned();
    let dialect = ctx.dialect;
    let preview = match rt::spawn_blocking(move || match checked_input {
        Ok(input) => analyser
            .with_resolved_input(input.as_ref().clone())
            .structure_only()
            .analyse(&text, dialect.name),
        Err(miss) => {
            let mut refused = AnalysisResult::default();
            dialect.name.clone_into(&mut refused.dialect);
            refused.analysis_context_unavailable = Some(miss);
            refused
        }
    })
    .await
    {
        Ok(analysis) => analysis,
        Err(error) => {
            report_analysis_worker_panic(client, ctx.uri, "recovery-input", &error).await;
            return ControlFlow::Break(true);
        }
    };
    if preview.analysis_context_unavailable.is_some() {
        return ControlFlow::Continue(Arc::new(preview));
    }
    let Some(input) = preview.resolved_input.clone() else {
        return ControlFlow::Continue(Arc::new(preview));
    };
    let widened = widen_recovery_extra_commands(recovery, extra, ctx.text, &preview).await;
    let text = ctx.text.to_owned();
    let disabled = disabled.clone();
    match rt::spawn_blocking(move || {
        {
            let mut analysis = StandaloneAnalyserInputs {
                disabled,
                mode,
                extra_commands: widened.names,
                pack_key: packs,
                resource,
            }
            .into_recovery_analyser()
            .with_file_path(path)
            .with_workspace_class_factories(factories)
            .with_workspace_subclass_methods(subclasses)
            .with_resolved_input(input)
            .analyse(&text, dialect.name);
            // This guards negative closure only. Recognition labels do not
            // issue bindings, original source words or a Native body entry.
            analysis.has_dynamic_providers |= widened.incomplete;
            Arc::new(analysis)
        }
    })
    .await
    {
        Ok(analysis) => ControlFlow::Continue(analysis),
        Err(error) => {
            report_analysis_worker_panic(client, ctx.uri, "recovery-path", &error).await;
            ControlFlow::Break(true)
        }
    }
}

async fn widen_recovery_extra_commands<Capture, Inventory>(
    ctx: RecoveryWorkspace<'_, Capture>,
    base: &HashSet<String>,
    text: &str,
    analysis: &AnalysisResult,
) -> RecoveryNames
where
    Capture: Future<Output = Inventory>,
    Inventory:
        Fn(&Path, Option<tcl_dialect::TclVersion>, &PackageResolver) -> ProviderInventoryResult,
{
    let Some(input) = tcl_binding::command_binding::body_report::current_analysis(text, analysis)
        .and_then(|(_, config)| {
            analysis.resolved_input.as_ref().filter(|input| {
                tcl_binding::registry_invocation::InvocationMetadataContext::for_source_input(
                    ctx.registry.facts(),
                    input,
                    config,
                    analysis.resolved_profile(),
                )
                .is_some()
            })
        })
    else {
        return RecoveryNames {
            names: Arc::new(base.clone()),
            incomplete: true,
        };
    };
    let mut base_key: Vec<String> = base.iter().cloned().collect();
    base_key.sort_unstable();
    let shared_key = SharedRecoveryKey {
        index_generation: ctx.workspace_index.read().await.generation(),
        resolver_revision: ctx.package_resolver.read().await.revision(),
        base: base_key,
    };
    let shared = shared_recovery_names(
        ctx.cache,
        ctx.workspace_index,
        ctx.package_resolver,
        &shared_key,
    )
    .await;
    let roots = requirements(analysis, ctx.prefer);
    if roots.is_empty() {
        return RecoveryNames {
            names: shared,
            incomplete: analysis.has_dynamic_providers,
        };
    }
    // Capture configuration/Salsa rows before taking the synchronous resolver
    // read. No resolver callback holds those handles or awaits another task.
    let sources = ctx.capture_sources.await;
    let resolver = ctx.package_resolver.read().await;
    let (commands, providers, incomplete) =
        package_recovery_names(&resolver, &sources, analysis, input, &roots);
    // Compare the newly projected source names too: reporting factory inputs
    // may change without changing a provider's text or availability context.
    let mut command_key: Vec<_> = commands.iter().cloned().collect();
    command_key.sort_unstable();
    let key = RecoveryNameKey {
        shared: shared_key,
        input: input.clone(),
        requires: roots,
        providers,
        commands: command_key,
        incomplete,
    };
    drop(resolver);
    {
        let cached = ctx.cache.lock().await;
        if let Some((cached_key, names)) = cached.widened.as_ref()
            && *cached_key == key
        {
            return names.clone();
        }
    }
    let mut names = (*shared).clone();
    names.extend(commands);
    let result = RecoveryNames {
        names: Arc::new(names),
        incomplete,
    };
    ctx.cache.lock().await.widened = Some((key, result.clone()));
    result
}

fn requirements(analysis: &AnalysisResult, prefer: PackagePrefer) -> Vec<Requirement> {
    analysis
        .package_requires
        .iter()
        .map(|required| {
            Requirement::from_source_requirement(
                required,
                tcl_ide_workspace::package_resolver::package_prefer_at(
                    analysis,
                    required.range.start(),
                    prefer,
                ),
            )
        })
        .collect()
}

fn package_recovery_names(
    resolver: &PackageResolver,
    sources: impl Fn(
        &Path,
        Option<tcl_dialect::TclVersion>,
        &PackageResolver,
    ) -> ProviderInventoryResult,
    analysis: &AnalysisResult,
    input: &ResolvedAnalysisInput,
    roots: &[Requirement],
) -> (HashSet<String>, Vec<RecoveryProviderKey>, bool) {
    let providers = std::cell::RefCell::new(Vec::new());
    let mut incomplete = analysis.has_dynamic_providers;
    let mut names = HashSet::new();
    let target = input.unit_profile().runtime_version();
    for root in roots {
        let version = root
            .key()
            .original()
            .and_then(|key| key.policy().recipe().tcl_version())
            .or(target);
        let inventory = |path: &Path| {
            let result = sources(path, version, resolver);
            providers.borrow_mut().push(RecoveryProviderKey {
                path: path.to_owned(),
                target: version,
                source: result
                    .as_ref()
                    .map(|row| (Arc::clone(&row.text), Arc::clone(&row.input)))
                    .map_err(Clone::clone),
            });
            result
        };
        let available = resolver.transitive_requirement_advice_with_context(
            std::slice::from_ref(root),
            version,
            &|path, parent| {
                let Ok(row) = inventory(path) else {
                    return vec![Requirement::new(
                        Key::Unknown,
                        Vec::new(),
                        false,
                        parent.prefer(),
                    )];
                };
                let mut dependencies = requirements(&row.analysis, parent.prefer());
                if row.analysis.has_dynamic_providers {
                    dependencies.push(Requirement::new(
                        Key::Unknown,
                        Vec::new(),
                        false,
                        parent.prefer(),
                    ));
                }
                dependencies
            },
        );
        for requirement in &available {
            incomplete |= requirement.key() == &Key::Unknown;
            // An unenumerable loader supplies no negative closure, even when
            // its advertisement exists or another provider supplied names.
            incomplete |= resolver
                .resolve_requirement_advice(requirement, version)
                .is_empty()
                && !registry_requirement(input.borrowed_context_registry().commands(), requirement);
        }
        let declarations = resolver.requirement_advice_defined_commands(
            &available.into_iter().collect::<Vec<_>>(),
            version,
            &|path| {
                inventory(path).map_or_else(
                    |_| Vec::new(),
                    |row| defined_original_commands_from_analysis(&row.text, &row.analysis),
                )
            },
        );
        for declaration in declarations {
            if let Some(spelling) = declaration.source_spelling() {
                tcl_compiler::analyser::utils::insert_qualified_and_tail(&mut names, &spelling);
            }
        }
    }
    let mut providers = providers.into_inner();
    incomplete |= providers.iter().any(|row| row.source.is_err());
    providers.sort_by(|left, right| {
        left.path.cmp(&right.path).then_with(|| {
            left.target
                .map(tcl_dialect::TclVersion::dialect_profile_name)
                .cmp(
                    &right
                        .target
                        .map(tcl_dialect::TclVersion::dialect_profile_name),
                )
        })
    });
    providers.dedup();
    (names, providers, incomplete)
}

fn registry_requirement(registry: &CommandRegistry, requirement: &Requirement) -> bool {
    requirement.key().matches_ascii_metadata("Tcl")
        || match requirement.key() {
            Key::Original(key) => std::str::from_utf8(key.bytes())
                .ok()
                .filter(|name| name.is_ascii())
                .is_some_and(|name| registry.provides_package(name)),
            Key::AuthoredMetadata(name) => registry.provides_package(name),
            Key::Unknown => false,
        }
}

async fn shared_recovery_names(
    cache: &Mutex<RecoveryNameCache>,
    workspace_index: &TrackedRwLock<WorkspaceIndex>,
    package_resolver: &RwLock<PackageResolver>,
    key: &SharedRecoveryKey,
) -> Arc<HashSet<String>> {
    {
        let cached = cache.lock().await;
        if let Some((cached_key, names)) = cached.shared.as_ref()
            && cached_key == key
        {
            return Arc::clone(names);
        }
    }
    let mut names: HashSet<String> = key.base.iter().cloned().collect();
    {
        let index = workspace_index.read().await;
        for proc in index.live_procs() {
            tcl_compiler::analyser::utils::insert_qualified_and_tail(
                &mut names,
                &proc.qualified_name,
            );
        }
        for class in index.live_classes() {
            tcl_compiler::analyser::utils::insert_qualified_and_tail(
                &mut names,
                &class.qualified_name,
            );
        }
    }
    for name in package_resolver.read().await.auto_command_names() {
        tcl_compiler::analyser::utils::insert_qualified_and_tail(&mut names, name);
    }
    let names = Arc::new(names);
    cache.lock().await.shared = Some((key.clone(), Arc::clone(&names)));
    names
}

/// Report a worker panic to the server log and the editor.
pub async fn report_analysis_worker_panic(
    client: &dyn ClientSink,
    uri: &Uri,
    stage: &str,
    err: &rt::JoinError,
) {
    let message = format!(
        "tcl-lsp: the {stage} diagnostics worker panicked analysing {} (is_panic={}). \
         No diagnostics are published for this document — it is NOT known to be clean. \
         Please report this with the file that triggered it.",
        uri.as_str(),
        err.is_panic(),
    );
    eprintln!("{message}");
    client.log_message(MessageType::ERROR, message).await;
}
