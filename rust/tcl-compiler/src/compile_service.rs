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

//! Compiler-backed implementation of the runtime compilation seam.
//!
//! A VM host must compile both optimised bytecode and bytecode whose command
//! invocations remain ordinary runtime dispatches. Keeping those paths here
//! makes the lowering mode, parse grammar, registry, expression dialect, and
//! bytecode profile one indivisible target selection.

#[cfg(test)]
use crate::cfg_builder::build_cfg_codegen_with_registry;
use crate::cfg_builder::{build_cfg_codegen_with_registry_and_context, prepare_cfg_context_bundle};
#[cfg(test)]
use crate::codegen::codegen_module;
use crate::codegen::codegen_module_with_command_mutations;
use crate::codegen::emitter::codegen_procedure_module_with_command_mutations;
use crate::lowering::{
    first_fatal_parse_error_with_config, lower_proc_body_module_before_callbacks,
    lower_script_module_before_callbacks,
};
use rustc_hash::FxHashMap;
use std::sync::{Arc, Mutex};
use tcl_dialect::{DialectProfile, TclVersion};
use tcl_lexer::{LexerConfig, ParseFault};
use tcl_registry::CommandRegistry;
use tcl_registry::model::{KeyedVersions, OverlayMiss};
use tcl_runtime_api::{
    CommandEvaluation, CompileError, CompileService, ExecutableArtifactStore, FatalTail,
    FileCompileInput, ProcedureCompilation, ProcedureCompileTarget, ProcedureDispatch,
    ScriptCommandPlan, ScriptCompileTarget,
};

enum RegistryTarget {
    Owned {
        // Boxed: a registry is far larger than the profile variant's one
        // pointer.
        registry: Box<CommandRegistry>,
        profile_views: Mutex<FxHashMap<&'static str, Arc<CommandRegistry>>>,
    },
    Profile(&'static CommandRegistry),
    /// The generation a workspace's packs installed under `overlay`, looked
    /// up at every compile: the packs' declarations are part of what a
    /// compile means, so a generation that is not there is a refusal to
    /// compile, never the plain registry under the packs' name.
    Overlay {
        profile: &'static DialectProfile,
        overlay: u64,
    },
}

/// The registry generation `overlay` names for `profile`, if its packs are
/// installed.
fn overlaid_registry(
    profile: &'static DialectProfile,
    overlay: u64,
) -> Result<Arc<CommandRegistry>, OverlayMiss> {
    let generation = tcl_registry::model::ingress::resolve_environment(profile.name)
        .context_registry(&KeyedVersions::default(), overlay)?;
    Ok(Arc::clone(generation.commands()))
}

/// The refusal a missing overlay becomes: the compile does not go ahead.
fn overlay_refusal(miss: &OverlayMiss) -> CompileError {
    CompileError(format!(
        "{miss}: a compile without the workspace's packs would give commands the wrong \
         meaning, so it is declined"
    ))
}

enum ProfileRegistry<'a> {
    Borrowed(&'a CommandRegistry),
    Cached(Arc<CommandRegistry>),
}

impl AsRef<CommandRegistry> for ProfileRegistry<'_> {
    fn as_ref(&self) -> &CommandRegistry {
        match self {
            Self::Borrowed(registry) => registry,
            Self::Cached(registry) => registry,
        }
    }
}

impl RegistryTarget {
    fn registry(&self) -> Result<ProfileRegistry<'_>, CompileError> {
        match self {
            Self::Owned { registry, .. } => Ok(ProfileRegistry::Borrowed(registry)),
            Self::Profile(registry) => Ok(ProfileRegistry::Borrowed(registry)),
            Self::Overlay { profile, overlay } => overlaid_registry(profile, *overlay)
                .map(ProfileRegistry::Cached)
                .map_err(|miss| overlay_refusal(&miss)),
        }
    }

    /// Select the registry axis for an explicit profile compile.
    ///
    /// An owned registry is an embedder's semantic command surface (including
    /// dynamically installed `SpecTcl` hooks), so changing the target profile
    /// must not replace it. A profile-backed service has no such override and
    /// follows the newly requested profile's shared registry generation. An
    /// overlay-backed service follows the requested profile too, at its own
    /// overlay: the workspace's packs are installed for every dialect, and a
    /// profile they are not installed for is a refusal.
    fn registry_for_profile(
        &self,
        profile: &'static DialectProfile,
    ) -> Result<ProfileRegistry<'_>, CompileError> {
        match self {
            Self::Owned {
                registry,
                profile_views,
            } => {
                let mut views = profile_views.lock().expect("profile registry view mutex");
                let view = views
                    .entry(profile.name)
                    .or_insert_with(|| Arc::new(registry.project_for_profile(profile)));
                Ok(ProfileRegistry::Cached(Arc::clone(view)))
            }
            Self::Profile(_) => Ok(ProfileRegistry::Borrowed(
                tcl_registry::model::ingress::static_context_for_profile(profile).commands(),
            )),
            Self::Overlay { overlay, .. } => overlaid_registry(profile, *overlay)
                .map(ProfileRegistry::Cached)
                .map_err(|miss| overlay_refusal(&miss)),
        }
    }
}

/// Select an executable store for a particular runtime input file.
pub type FileArtifactStores = Arc<
    dyn Fn(
            FileCompileInput<'_>,
            &'static DialectProfile,
        ) -> Option<Arc<dyn ExecutableArtifactStore>>
        + Send
        + Sync,
>;

/// A complete compiler-backed [`CompileService`] for the Tcl bytecode VM.
///
/// Construct profile-less/default-registry consumers with [`Self::new`].
/// Release- or dialect-aware consumers use [`Self::for_profile`], which obtains
/// the registry and lexer grammar through the resolved-profile ingress seam.
/// Both forms support optimised and plain-dispatch compilation.
pub struct BytecodeCompileService {
    registry: RegistryTarget,
    config: LexerConfig,
    profile: Option<&'static DialectProfile>,
    artifacts: Option<Arc<dyn ExecutableArtifactStore>>,
    file_artifacts: Option<FileArtifactStores>,
}

impl BytecodeCompileService {
    /// Build a service for a profile-less registry and the default Tcl grammar.
    #[must_use]
    pub fn new(registry: CommandRegistry) -> Self {
        Self {
            registry: RegistryTarget::Owned {
                registry: Box::new(registry),
                profile_views: Mutex::new(FxHashMap::default()),
            },
            // dialect-drift-ok: profile-less ingress; document callers use for_profile.
            config: LexerConfig::default(),
            profile: None,
            artifacts: None,
            file_artifacts: None,
        }
    }

    /// Build a service for one resolved dialect profile.
    #[must_use]
    pub fn for_profile(profile: &'static DialectProfile) -> Self {
        Self {
            registry: RegistryTarget::Profile(
                tcl_registry::model::ingress::static_context_for_profile(profile).commands(),
            ),
            config: LexerConfig::from_grammar(profile.grammar),
            profile: Some(profile),
            artifacts: None,
            file_artifacts: None,
        }
    }

    /// Build a service for one resolved dialect profile whose registry
    /// carries the workspace pack overlay `overlay` — the key the packs'
    /// owner installed them under, which the editor's queries thread as
    /// `spec_pack_key`. `0` is no overlay and is [`Self::for_profile`].
    ///
    /// The overlay is looked up, never built: its contents come from the
    /// pack loader, which this crate cannot depend on. It is looked up again
    /// for every compile, so a service built while the packs were installed
    /// still declines to compile once their generation has been retired,
    /// rather than compiling against the registry the packs are missing from.
    ///
    /// # Errors
    ///
    /// [`OverlayMiss`] when `overlay` is non-zero and its packs are not
    /// installed for `profile`.
    pub fn for_profile_with_overlay(
        profile: &'static DialectProfile,
        overlay: u64,
    ) -> Result<Self, OverlayMiss> {
        if overlay == 0 {
            return Ok(Self::for_profile(profile));
        }
        overlaid_registry(profile, overlay)?;
        Ok(Self {
            registry: RegistryTarget::Overlay { profile, overlay },
            config: LexerConfig::from_grammar(profile.grammar),
            profile: Some(profile),
            artifacts: None,
            file_artifacts: None,
        })
    }

    /// Attach an executable cache scoped by the caller to this source,
    /// registry, sandbox capabilities and trust policy.
    #[must_use]
    pub fn with_executable_artifacts(mut self, store: Arc<dyn ExecutableArtifactStore>) -> Self {
        self.artifacts = Some(store);
        self
    }

    /// Attach an application-managed cache only for sourced runtime files.
    #[must_use]
    pub fn with_file_artifacts(mut self, stores: FileArtifactStores) -> Self {
        self.file_artifacts = Some(stores);
        self
    }

    fn module_key(
        profile: &'static DialectProfile,
        source: &str,
        namespace: &str,
        dispatch: u8,
        parameters: &[String],
    ) -> u128 {
        let mut hash = xxhash_rust::xxh3::Xxh3::new();
        hash.update(&tcl_bytecode::cache::VERSION.to_le_bytes());
        hash.update(&[dispatch]);
        for field in [profile.name, source, namespace]
            .into_iter()
            .chain(parameters.iter().map(String::as_str))
        {
            hash.update(&(field.len() as u64).to_le_bytes());
            hash.update(field.as_bytes());
        }
        hash.digest128()
    }

    fn restore_module(
        store: &dyn ExecutableArtifactStore,
        key: u128,
        profile: &'static DialectProfile,
        source: &str,
        namespace: &str,
    ) -> Option<tcl_bytecode::ModuleAsm> {
        let module = tcl_bytecode::cache::decode(&store.restore(key)?)?;
        (std::ptr::eq(module.profile, profile)
            && module.source == source
            && module.source_namespace == namespace)
            .then_some(module)
    }

    fn cached_module(
        store: Option<&dyn ExecutableArtifactStore>,
        profile: &'static DialectProfile,
        source: &str,
        namespace: &str,
        dispatch: u8,
        parameters: &[String],
        compile: impl FnOnce() -> Result<tcl_bytecode::ModuleAsm, CompileError>,
    ) -> Result<tcl_bytecode::ModuleAsm, CompileError> {
        let Some(store) = store.filter(|store| store.enabled()) else {
            return compile();
        };
        let key = Self::module_key(profile, source, namespace, dispatch, parameters);
        if let Some(module) = Self::restore_module(store, key, profile, source, namespace) {
            return Ok(module);
        }
        let started = std::time::Instant::now();
        let module = compile()?;
        let rebuild_ms = u64::try_from(started.elapsed().as_millis())
            .unwrap_or(u64::MAX)
            .max(1);
        let saved = module.clone();
        store.queue(
            key,
            rebuild_ms,
            Box::new(move || tcl_bytecode::cache::encode(&saved)),
        );
        Ok(module)
    }

    fn compile_script_with_artifacts(
        &self,
        target: ScriptCompileTarget<'_>,
        profile: &'static DialectProfile,
        plain: bool,
        store: Option<&dyn ExecutableArtifactStore>,
    ) -> Result<tcl_bytecode::ModuleAsm, CompileError> {
        let registry = self.registry.registry_for_profile(profile)?;
        let dispatch =
            2 * u8::from(plain) + u8::from(target.evaluation == CommandEvaluation::Direct);
        // A stored module serves later runs, so it holds its procedures too.
        let procedures = if store.is_some_and(ExecutableArtifactStore::enabled) {
            ProcedureCompilation::WithScript
        } else {
            target.procedures
        };
        Self::cached_module(
            store,
            profile,
            target.source,
            target.namespace,
            dispatch,
            &[],
            || {
                Self::compile_target_with(
                    ScriptCompileTarget {
                        procedures,
                        ..target
                    },
                    plain,
                    registry.as_ref(),
                    LexerConfig::from_grammar(profile.grammar),
                    Some(profile),
                )
            },
        )
    }

    fn compile_target(
        &self,
        source: &str,
        plain_command_dispatch: bool,
    ) -> Result<tcl_bytecode::ModuleAsm, CompileError> {
        let registry = self.registry.registry()?;
        Self::compile_target_with(
            ScriptCompileTarget {
                source,
                namespace: "",
                evaluation: CommandEvaluation::Compiled,
                procedures: ProcedureCompilation::WithScript,
            },
            plain_command_dispatch,
            registry.as_ref(),
            self.config,
            self.profile,
        )
    }

    fn compile_target_for_profile(
        &self,
        source: &str,
        plain_command_dispatch: bool,
        profile: &'static DialectProfile,
    ) -> Result<tcl_bytecode::ModuleAsm, CompileError> {
        let registry = self.registry.registry_for_profile(profile)?;
        Self::compile_target_with(
            ScriptCompileTarget {
                source,
                namespace: "",
                evaluation: CommandEvaluation::Compiled,
                procedures: ProcedureCompilation::WithScript,
            },
            plain_command_dispatch,
            registry.as_ref(),
            LexerConfig::from_grammar(profile.grammar),
            Some(profile),
        )
    }

    fn compile_target_with(
        target: ScriptCompileTarget<'_>,
        plain_command_dispatch: bool,
        registry: &CommandRegistry,
        config: LexerConfig,
        profile: Option<&'static DialectProfile>,
    ) -> Result<tcl_bytecode::ModuleAsm, CompileError> {
        if let Some(message) = first_fatal_parse_error_with_config(target.source, config) {
            return Err(CompileError(message));
        }
        let ir = lower_script_module_before_callbacks(
            target.source,
            target.namespace,
            registry,
            config,
            profile,
            plain_command_dispatch,
            target.procedures,
        );
        let mut ir = crate::inlining::inline_reference_bodies(ir, registry, config, profile);
        ir.top_level_evaluation = target.evaluation;
        let prepared = prepare_cfg_context_bundle(&ir, registry);
        ir.deferred_writes = crate::deferred_writes::scan_module(&ir, registry, Some(&prepared));
        let cfg =
            build_cfg_codegen_with_registry_and_context(&ir, false, registry, &prepared, config);
        let command_mutations = crate::command_binding::scan_module_command_mutations_with_bindings(
            &ir,
            registry,
            prepared.command_bindings(),
            prepared.alias_trace,
        );
        Ok(codegen_module_with_command_mutations(
            &cfg,
            &ir,
            registry,
            &command_mutations,
        ))
    }

    fn compile_procedure_target_with(
        target: ProcedureCompileTarget<'_>,
        plain_command_dispatch: bool,
        registry: &CommandRegistry,
        config: LexerConfig,
        profile: &'static DialectProfile,
    ) -> Result<tcl_bytecode::ModuleAsm, CompileError> {
        if let Some(message) = first_fatal_parse_error_with_config(target.source, config) {
            return Err(CompileError(message));
        }
        let ir = lower_proc_body_module_before_callbacks(
            target.source,
            target.namespace,
            registry,
            config,
            Some(profile),
            plain_command_dispatch,
        );
        let mut ir = crate::inlining::inline_reference_bodies(ir, registry, config, Some(profile));
        let prepared = prepare_cfg_context_bundle(&ir, registry);
        ir.deferred_writes = crate::deferred_writes::scan_module(&ir, registry, Some(&prepared));
        let cfg =
            build_cfg_codegen_with_registry_and_context(&ir, false, registry, &prepared, config);
        let command_mutations = crate::command_binding::scan_module_command_mutations_with_bindings(
            &ir,
            registry,
            prepared.command_bindings(),
            prepared.alias_trace,
        );
        let params: Vec<&str> = target.parameters.iter().map(String::as_str).collect();
        Ok(codegen_procedure_module_with_command_mutations(
            &cfg,
            &ir,
            &params,
            registry,
            &command_mutations,
        ))
    }
}

impl Default for BytecodeCompileService {
    fn default() -> Self {
        Self::new(CommandRegistry::build_default())
    }
}

impl CompileService for BytecodeCompileService {
    type Module = tcl_bytecode::ModuleAsm;

    fn compile(&self, source: &str) -> Result<Self::Module, CompileError> {
        self.compile_target(source, false)
    }

    fn compile_for_profile(
        &self,
        source: &str,
        profile: &'static DialectProfile,
    ) -> Result<Self::Module, CompileError> {
        self.compile_target_for_profile(source, false, profile)
    }

    fn compile_script_for_profile(
        &self,
        target: ScriptCompileTarget<'_>,
        profile: &'static DialectProfile,
    ) -> Result<Self::Module, CompileError> {
        self.compile_script_with_artifacts(target, profile, false, self.artifacts.as_deref())
    }

    fn compile_file_for_profile(
        &self,
        target: ScriptCompileTarget<'_>,
        file: FileCompileInput<'_>,
        profile: &'static DialectProfile,
        plain: bool,
    ) -> Result<Self::Module, CompileError> {
        let store = self
            .file_artifacts
            .as_ref()
            .and_then(|stores| stores(file, profile));
        self.compile_script_with_artifacts(target, profile, plain, store.as_deref())
    }

    fn restore_file_for_profile(
        &self,
        target: ScriptCompileTarget<'_>,
        file: FileCompileInput<'_>,
        profile: &'static DialectProfile,
        plain: bool,
    ) -> Option<Self::Module> {
        let store = self.file_artifacts.as_ref()?(file, profile)?;
        if !store.enabled() {
            return None;
        }
        let dispatch =
            2 * u8::from(plain) + u8::from(target.evaluation == CommandEvaluation::Direct);
        let key = Self::module_key(profile, target.source, target.namespace, dispatch, &[]);
        Self::restore_module(
            store.as_ref(),
            key,
            profile,
            target.source,
            target.namespace,
        )
    }

    fn compile_traced(&self, source: &str) -> Result<Self::Module, CompileError> {
        self.compile_target(source, true)
    }

    fn compile_traced_for_profile(
        &self,
        source: &str,
        profile: &'static DialectProfile,
    ) -> Result<Self::Module, CompileError> {
        self.compile_target_for_profile(source, true, profile)
    }

    fn compile_plain_script_for_profile(
        &self,
        target: ScriptCompileTarget<'_>,
        profile: &'static DialectProfile,
    ) -> Result<Self::Module, CompileError> {
        self.compile_script_with_artifacts(target, profile, true, self.artifacts.as_deref())
    }

    fn script_command_plan_for_profile(
        &self,
        source: &str,
        profile: &'static DialectProfile,
    ) -> ScriptCommandPlan {
        let segmented = crate::lowering::command_at_time_script_with_config(
            source,
            LexerConfig::from_grammar(profile.grammar),
        );
        match segmented.fatal_tail {
            Some((start, message, fault)) => ScriptCommandPlan {
                complete_prefix_len: start,
                // `command_at_time_script_with_config` truncates the command
                // list at the cut, so this is exactly the prefix's command
                // count — zero when the *first* command is the malformed one,
                // however much leading whitespace or comment `start` spans.
                complete_prefix_commands: segmented.commands.len(),
                fatal_tail: Some(fatal_tail_frame(
                    source,
                    start,
                    message,
                    fault,
                    profile.vm_runtime_version,
                )),
            },
            None => ScriptCommandPlan::complete(source.len()),
        }
    }

    fn compile_failure_for_profile(
        &self,
        source: &str,
        profile: &'static DialectProfile,
        unit: tcl_runtime_api::CompileUnit,
    ) -> Option<tcl_runtime_api::CompileFailure> {
        let registry = self.registry.registry_for_profile(profile).ok()?;
        crate::compile_84::compile_failure(source, registry.as_ref(), profile, unit)
    }

    fn compile_procedure_for_profile(
        &self,
        target: ProcedureCompileTarget<'_>,
        profile: &'static DialectProfile,
        dispatch: ProcedureDispatch,
    ) -> Result<Self::Module, CompileError> {
        let registry = self.registry.registry_for_profile(profile)?;
        let plain = dispatch == ProcedureDispatch::Plain;
        Self::cached_module(
            self.artifacts.as_deref(),
            profile,
            target.source,
            target.namespace,
            if plain { 5 } else { 4 },
            target.parameters,
            || {
                Self::compile_procedure_target_with(
                    target,
                    plain,
                    registry.as_ref(),
                    LexerConfig::from_grammar(profile.grammar),
                    profile,
                )
            },
        )
    }
}

/// Build the malformed tail's error with the context C's `while executing`
/// frame quotes.
///
/// C reports a parse failure through `Tcl_LogCommandInfo`, quoting from the
/// command's first byte to where the release ends it
/// ([`ParseFault::frame_end`]). 8.6 and later quote through
/// `parsePtr->term`, the construct that failed, however deeply it is nested:
///
/// | source | C quotes from 8.6 |
/// |---|---|
/// | `set x "` | `set x "` |
/// | `set x "abc\ndef` | `set x "` |
/// | `set x [foo bar` | `set x [` |
/// | `set x [list "oops]` | `set x [list "` |
///
/// 8.4 and 8.5 quote the rest of the source instead, less a last byte that is
/// the construct itself.
///
/// The term is checked against the message before it is trusted: the byte it
/// points at must be the one that opens the construct the message names. A
/// term that fails the check gets no frame and the caller logs the bare
/// message, because a wrong frame that looks right is worse than none.
/// Whether the byte at `term` opens the construct `message` names.
///
/// C's term for an unterminated construct is the character that opened it, so
/// the pair is self-checking. A message C reports *in place* — the
/// `extra characters after …` family — constrains nothing, and is accepted.
fn term_opens_the_named_construct(source: &str, term: usize, message: &str) -> bool {
    let opener = match message {
        tcl_lexer::word_parts::MISSING_QUOTE => b'"',
        tcl_lexer::word_parts::MISSING_CLOSE_BRACE | tcl_lexer::MISSING_CLOSE_BRACE_FOR_VAR => b'{',
        tcl_lexer::word_parts::MISSING_CLOSE_BRACKET => b'[',
        tcl_lexer::word_parts::MISSING_PAREN | tcl_lexer::INVALID_CHARACTER_IN_ARRAY_INDEX => b'(',
        _ => return true,
    };
    source.as_bytes().get(term) == Some(&opener)
}

pub(crate) fn fatal_tail_frame(
    source: &str,
    start: usize,
    message: String,
    fault: Option<ParseFault>,
    release: TclVersion,
) -> FatalTail {
    let end = fault
        .filter(|fault| fault.term >= start)
        .filter(|fault| term_opens_the_named_construct(source, fault.term, fault.message))
        // A multi-byte character at the end would otherwise be cut
        // mid-sequence.
        .map(|fault| {
            let mut end = fault.frame_end(release, source.len());
            while end < source.len() && !source.is_char_boundary(end) {
                end += 1;
            }
            end
        });
    // No trustworthy term, so no frame. The caller then logs the bare
    // message, which is what it did before the frame existed.
    let Some(end) = end else {
        return FatalTail::message_only(message);
    };
    let command_text = source.get(start..end).unwrap_or_default().to_owned();
    let line = u32::try_from(
        source
            .get(..start)
            .unwrap_or_default()
            .bytes()
            .filter(|b| *b == b'\n')
            .count()
            + 1,
    )
    .unwrap_or(u32::MAX);
    FatalTail {
        message,
        command_text,
        line,
        compile_info: None,
        error_code: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lowering::lower_to_ir_for_bytecode_with_dialect;

    #[test]
    fn executable_artifacts_reuse_procedures_only_under_the_same_compile_inputs() {
        #[derive(Default)]
        struct Artifacts(Mutex<std::collections::BTreeMap<u128, Vec<u8>>>);
        impl ExecutableArtifactStore for Artifacts {
            fn restore(&self, key: u128) -> Option<Vec<u8>> {
                self.0.lock().unwrap().get(&key).cloned()
            }

            fn queue(
                &self,
                key: u128,
                _: u64,
                encode: Box<dyn FnOnce() -> Option<Vec<u8>> + Send>,
            ) {
                let old = self
                    .0
                    .lock()
                    .unwrap()
                    .insert(key, encode().expect("encodable bytecode"));
                assert!(
                    old.is_none(),
                    "a compatible artifact must bypass compilation"
                );
            }
        }

        let artifacts = Arc::new(Artifacts::default());
        let profile = DialectProfile::find("tcl8.6").unwrap();
        let compiler = BytecodeCompileService::for_profile(profile)
            .with_executable_artifacts(Arc::clone(&artifacts) as Arc<dyn ExecutableArtifactStore>);
        let parameters = ["n".to_owned()];
        let procedure = ProcedureCompileTarget {
            source: "return [expr {$n + 1}]",
            parameters: &parameters,
            namespace: "fixture",
        };
        let compile = |target, profile| {
            compiler
                .compile_procedure_for_profile(target, profile, ProcedureDispatch::Plain)
                .unwrap()
        };
        let cold = compile(procedure, profile);
        let warm = compile(procedure, profile);
        assert_eq!(cold.top_level.instructions, warm.top_level.instructions);
        assert_eq!(artifacts.0.lock().unwrap().len(), 1);
        let newer = DialectProfile::find("tcl9.0").unwrap();
        let _ = compile(procedure, newer);
        let replacement = ProcedureCompileTarget {
            namespace: "other",
            ..procedure
        };
        let _ = compile(replacement, profile);
        assert_eq!(artifacts.0.lock().unwrap().len(), 3);

        // A SpecTcl sandbox uses the permissive Tcl VM profile. A saved
        // procedure for that profile must restore just like a catalogue one.
        let sandbox = DialectProfile::plain_tcl();
        let cold = compile(procedure, sandbox);
        let warm = compile(procedure, sandbox);
        assert!(std::ptr::eq(warm.profile, sandbox));
        assert_eq!(cold.top_level.instructions, warm.top_level.instructions);
        assert_eq!(artifacts.0.lock().unwrap().len(), 4);
    }

    #[test]
    fn only_a_module_that_is_not_stored_leaves_procedures_to_their_first_calls() {
        struct Discard;
        impl ExecutableArtifactStore for Discard {
            fn restore(&self, _: u128) -> Option<Vec<u8>> {
                None
            }

            fn queue(&self, _: u128, _: u64, _: Box<dyn FnOnce() -> Option<Vec<u8>> + Send>) {}
        }

        let profile = DialectProfile::find("tcl9.0").unwrap();
        let held = |service: &BytecodeCompileService, procedures| {
            let target = ScriptCompileTarget {
                source: "proc p {} {return 1}\nproc n::q {} {return 2}\np",
                namespace: "",
                evaluation: CommandEvaluation::Compiled,
                procedures,
            };
            let module = service.compile_script_for_profile(target, profile).unwrap();
            module.procedures.len()
        };
        let service = BytecodeCompileService::for_profile(profile);
        assert_eq!(held(&service, ProcedureCompilation::WithScript), 2);
        assert_eq!(held(&service, ProcedureCompilation::AtFirstCall), 0);
        let stored = service.with_executable_artifacts(Arc::new(Discard));
        assert_eq!(held(&stored, ProcedureCompilation::AtFirstCall), 2);
    }

    /// The registry a profile-backed service compiles `profile` against.
    fn profile_registry<'a>(
        service: &'a BytecodeCompileService,
        profile: &'static DialectProfile,
    ) -> ProfileRegistry<'a> {
        service
            .registry
            .registry_for_profile(profile)
            .expect("a profile-backed registry")
    }

    fn registry_with_custom_list_expr_hook() -> CommandRegistry {
        let mut registry = CommandRegistry::build_default();
        let mut custom = registry.get("list").expect("list spec").clone();
        // SpecTcl overrides are commonly profile-independent authored rows.
        // They must still replace the core row after an explicit-profile
        // compiler projection.
        custom.surface = None;
        custom.lowering_hook = Some(tcl_registry::hooks::LoweringHookId::Expr);
        custom.inline_codegen_hook = Some(tcl_registry::hooks::InlineCodegenHookId::Expr);
        registry.insert(custom);
        registry
    }

    #[test]
    fn service_marks_plain_dispatch_and_preserves_profile() {
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile();
        let service = BytecodeCompileService::for_profile(profile);
        let fast = service.compile("expr {1 + 2}").unwrap();
        let plain = service.compile_traced("expr {1 + 2}").unwrap();

        assert!(std::ptr::eq(fast.profile, profile));
        assert!(std::ptr::eq(plain.profile, profile));
        assert!(!fast.plain_command_dispatch);
        assert!(plain.plain_command_dispatch);
        assert!(plain.top_level.plain_command_dispatch);
        assert!(plain.top_level.command_bindings.is_empty());
    }

    #[test]
    fn plain_dispatch_does_not_append_builtin_error_semantics() {
        let service = BytecodeCompileService::default();
        let plain = service.compile_traced("error \"boom\"").unwrap();
        let ops: Vec<_> = plain
            .top_level
            .instructions
            .iter()
            .map(|instruction| instruction.op)
            .collect();
        assert_eq!(
            ops.iter()
                .filter(|op| matches!(
                    op,
                    tcl_bytecode::Op::INVOKE_STK1 | tcl_bytecode::Op::INVOKE_STK4
                ))
                .count(),
            1,
            "plain compilation must contain one runtime dispatch: {ops:?}"
        );
        assert!(
            !ops.contains(&tcl_bytecode::Op::RETURN_IMM),
            "plain compilation must not append the registry builtin's completion: {ops:?}"
        );
    }

    #[test]
    fn owned_registry_tcl84_projection_keeps_user_throw_fallthrough() {
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile();
        let service = BytecodeCompileService::new(CommandRegistry::build_default());
        let module = service
            .compile_procedure_for_profile(
                ProcedureCompileTarget {
                    // Tcl 8.4 has no builtin `throw`, so both spellings can be
                    // user procedures and neither may terminate CFG lowering.
                    source: "throw; after_throw",
                    parameters: &[],
                    namespace: "",
                },
                profile,
                ProcedureDispatch::Optimised,
            )
            .unwrap();
        let invoke_count = module
            .top_level
            .instructions
            .iter()
            .filter(|instruction| {
                matches!(
                    instruction.op,
                    tcl_bytecode::Op::INVOKE_STK1 | tcl_bytecode::Op::INVOKE_STK4
                )
            })
            .count();
        assert_eq!(
            invoke_count, 2,
            "the call after Tcl 8.4's user-bindable `throw` must remain reachable: {:?}",
            module.top_level.instructions
        );
    }

    #[test]
    fn plain_procedure_dispatch_does_not_specialise_internal_dict_loops() {
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let service = BytecodeCompileService::for_profile(profile);
        for command in ["::tcl::dict::for", "::tcl::dict::map"] {
            let source = format!("{command} {{k v}} {{a 1}} {{set seen $k}}");
            let module = service
                .compile_procedure_for_profile(
                    ProcedureCompileTarget {
                        source: &source,
                        parameters: &[],
                        namespace: "",
                    },
                    profile,
                    ProcedureDispatch::Plain,
                )
                .unwrap();
            let ops: Vec<_> = module
                .top_level
                .instructions
                .iter()
                .map(|instruction| instruction.op)
                .collect();
            assert!(
                ops.iter().any(|op| matches!(
                    op,
                    tcl_bytecode::Op::INVOKE_STK1 | tcl_bytecode::Op::INVOKE_STK4
                )),
                "{command} must retain runtime command dispatch: {ops:?}"
            );
            assert!(
                !ops.contains(&tcl_bytecode::Op::DICT_FIRST)
                    && !ops.contains(&tcl_bytecode::Op::DICT_NEXT),
                "{command} must not use builtin dict-loop opcodes: {ops:?}"
            );
        }
    }

    #[test]
    fn procedure_target_seeds_params_and_supports_both_dispatch_modes() {
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let service = BytecodeCompileService::for_profile(profile);
        let parameters = vec!["value".to_owned(), "suffix".to_owned()];
        let target = ProcedureCompileTarget {
            source: "append value $suffix; return $value",
            parameters: &parameters,
            namespace: "example",
        };
        let fast = service
            .compile_procedure_for_profile(target, profile, ProcedureDispatch::Optimised)
            .unwrap();
        let plain = service
            .compile_procedure_for_profile(target, profile, ProcedureDispatch::Plain)
            .unwrap();

        assert_eq!(&fast.top_level.lvt.entries()[..2], ["value", "suffix"]);
        assert!(std::ptr::eq(fast.profile, profile));
        assert!(!fast.top_level.plain_command_dispatch);
        assert!(
            fast.top_level
                .command_bindings
                .iter()
                .any(|binding| binding.name == "append" && binding.identity == "append")
        );
        assert!(plain.top_level.plain_command_dispatch);
        assert!(plain.top_level.command_bindings.is_empty());

        let static_proc = service
            .compile("proc p {} {mutate; if {1} {return yes}}")
            .unwrap();
        assert_eq!(
            static_proc.procedure_provenance["::p"],
            tcl_bytecode::ProcedureProvenance {
                name: "::p".to_owned(),
                parameters: String::new(),
                body: "mutate; if {1} {return yes}".to_owned(),
            }
        );
    }

    #[test]
    fn procedure_target_matches_static_proc_across_profiles_and_dispatches() {
        // Keep the cases together: each exercises module state a
        // procedure-target lowering must assemble the same way a static
        // `proc` body does (procedure frame/LVT, namespace resolution, nested and
        // const-materialised procedures, command aliases and rename, and
        // namespace directives).
        let body = "namespace import ::source::*\n\
                    namespace export exposed\n\
                    interp alias {} mirror {} append\n\
                    mirror value $suffix\n\
                    rename mirror appended\n\
                    appended value !\n\
                    set child_body {return child}\n\
                    proc child {} $child_body\n\
                    return $value";
        let parameters = vec!["value".to_owned(), "suffix".to_owned()];

        for environment in ["tcl8.4", "tcl9.0"] {
            let profile =
                tcl_registry::model::ingress::resolve_environment(environment).analyser_profile();
            let service = BytecodeCompileService::for_profile(profile);
            let static_source = format!("proc ::matrix::p {{value suffix}} {{{body}}}");
            let static_module = service
                .compile_for_profile(&static_source, profile)
                .unwrap();
            let static_ir = lower_to_ir_for_bytecode_with_dialect(
                &static_source,
                profile_registry(&service, profile).as_ref(),
                LexerConfig::from_grammar(profile.grammar),
                Some(profile),
            );

            for dispatch in [ProcedureDispatch::Optimised, ProcedureDispatch::Plain] {
                let direct_ir = lower_proc_body_module_before_callbacks(
                    body,
                    "matrix",
                    profile_registry(&service, profile).as_ref(),
                    LexerConfig::from_grammar(profile.grammar),
                    Some(profile),
                    dispatch == ProcedureDispatch::Plain,
                );
                let direct_module = service
                    .compile_procedure_for_profile(
                        ProcedureCompileTarget {
                            source: body,
                            parameters: &parameters,
                            namespace: "matrix",
                        },
                        profile,
                        dispatch,
                    )
                    .unwrap();
                let static_proc = &static_module.procedures["::matrix::p"];
                let direct_proc = &direct_module.top_level;

                if dispatch == ProcedureDispatch::Optimised {
                    assert_eq!(
                        static_proc.lvt.entries(),
                        direct_proc.lvt.entries(),
                        "{environment:?} procedure parameters/LVT"
                    );
                    assert_eq!(
                        static_proc.literals.entries(),
                        direct_proc.literals.entries(),
                        "{environment:?} literal materialisation"
                    );
                    let mut static_instructions = static_proc.instructions.clone();
                    let mut direct_instructions = direct_proc.instructions.clone();
                    // Static proc spans refer to the enclosing module while a
                    // direct target starts at offset zero; every codegen fact
                    // other than that coordinate system must agree.
                    for instruction in static_instructions
                        .iter_mut()
                        .chain(direct_instructions.iter_mut())
                    {
                        instruction.source_span = None;
                    }
                    assert_eq!(
                        static_instructions, direct_instructions,
                        "{environment:?} procedure instruction shape"
                    );
                    assert_eq!(
                        static_proc.labels, direct_proc.labels,
                        "{environment:?} procedure labels"
                    );
                    assert_eq!(
                        static_proc.loop_targets, direct_proc.loop_targets,
                        "{environment:?} loop targets"
                    );
                    assert_eq!(
                        static_proc.command_bindings, direct_proc.command_bindings,
                        "{environment:?} command bindings"
                    );
                    assert!(
                        direct_module.procedures.contains_key("::matrix::child"),
                        "{environment:?} lost materialised nested proc"
                    );
                } else {
                    assert!(direct_proc.plain_command_dispatch);
                    assert!(direct_proc.command_bindings.is_empty());
                }
                assert_eq!(
                    static_ir.namespace_imports, direct_ir.namespace_imports,
                    "{environment:?} {dispatch:?} namespace imports"
                );
                assert_eq!(
                    static_ir.namespace_exports, direct_ir.namespace_exports,
                    "{environment:?} {dispatch:?} namespace exports"
                );
            }
        }
    }

    #[test]
    fn procedure_target_roots_literal_colon_constructed_namespace_once() {
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let service = BytecodeCompileService::for_profile(profile);
        let registry = profile_registry(&service, profile);
        let config = LexerConfig::from_grammar(profile.grammar);
        let body = "namespace export exposed\n\
                    proc child {} {return [namespace current]}\n\
                    return [namespace current]";
        let direct_ir = lower_proc_body_module_before_callbacks(
            body,
            ":",
            registry.as_ref(),
            config,
            Some(profile),
            false,
        );
        let direct_module = service
            .compile_procedure_for_profile(
                ProcedureCompileTarget {
                    source: body,
                    parameters: &[],
                    namespace: ":",
                },
                profile,
                ProcedureDispatch::Optimised,
            )
            .expect("literal-colon procedure target compiles");

        assert_eq!(
            direct_ir.namespace_exports,
            [(":::".to_owned(), "exposed".to_owned())]
        );
        assert!(direct_ir.procedures.contains_key(":::::child"));
        assert!(direct_module.procedures.contains_key(":::::child"));

        let static_source = "namespace eval : {\
            proc p {} {\
                namespace export exposed\n\
                proc child {} {return [namespace current]}\n\
                return [namespace current]\
            }\
        }";
        let static_ir = lower_to_ir_for_bytecode_with_dialect(
            static_source,
            registry.as_ref(),
            config,
            Some(profile),
        );
        assert_eq!(static_ir.namespace_exports, direct_ir.namespace_exports);
        assert!(static_ir.procedures.contains_key(":::::p"));
    }

    #[test]
    fn tcl84_profile_projection_preserves_owned_hooks_in_fast_and_plain_modes() {
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile();
        let service = BytecodeCompileService::new(registry_with_custom_list_expr_hook());
        let fast = service
            .compile_for_profile("list {1 + 2}", profile)
            .unwrap();
        let plain = service
            .compile_traced_for_profile("list {1 + 2}", profile)
            .unwrap();

        assert!(std::ptr::eq(fast.profile, profile));
        assert!(std::ptr::eq(plain.profile, profile));
        assert!(
            fast.top_level
                .command_bindings
                .iter()
                .any(|binding| { binding.name == "list" && binding.identity == "list" })
        );
        assert!(
            fast.top_level
                .instructions
                .iter()
                .all(|instruction| instruction.op != tcl_bytecode::Op::INVOKE_STK1),
            "the owned Expr hook must lower the custom list spec: {:?}",
            fast.top_level.instructions,
        );
        assert!(plain.plain_command_dispatch);
        assert!(plain.top_level.plain_command_dispatch);
        assert!(plain.top_level.command_bindings.is_empty());
        assert!(
            plain
                .top_level
                .instructions
                .iter()
                .any(|instruction| instruction.op == tcl_bytecode::Op::INVOKE_STK1)
        );
    }

    #[test]
    fn lowering_provenance_is_exact_and_escaped_heads_stay_generic() {
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let service = BytecodeCompileService::for_profile(profile);
        let direct = service.compile_for_profile("set x OLD", profile).unwrap();
        assert!(
            direct
                .top_level
                .command_bindings
                .iter()
                .any(|binding| binding.name == "set" && binding.identity == "set"),
            "a consumed lowering hook must retain its exact registry binding: {:?}",
            direct.top_level.command_bindings,
        );

        let escaped = service
            .compile_for_profile(r"se\x74 x OLD", profile)
            .unwrap();
        assert!(
            escaped.top_level.command_bindings.is_empty(),
            "lowering must not forge a binding for a head it did not resolve: {:?}",
            escaped.top_level.command_bindings,
        );
        assert!(
            escaped
                .top_level
                .instructions
                .iter()
                .any(|instruction| matches!(
                    instruction.op,
                    tcl_bytecode::Op::INVOKE_STK1 | tcl_bytecode::Op::INVOKE_STK4
                )),
            "the escaped head must remain on live runtime dispatch: {:?}",
            escaped.top_level.instructions,
        );
    }

    #[test]
    fn fallback_lowering_shape_does_not_claim_a_binding() {
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let service = BytecodeCompileService::for_profile(profile);
        let specialised = service
            .compile_for_profile("return value", profile)
            .unwrap();
        assert!(
            specialised
                .top_level
                .command_bindings
                .iter()
                .any(|binding| binding.name == "return" && binding.identity == "return")
        );

        let fallback = service
            .compile_for_profile("return -code ok value", profile)
            .unwrap();
        assert!(
            !fallback
                .top_level
                .command_bindings
                .iter()
                .any(|binding| binding.name == "return"),
            "a runtime-dispatched Barrier must not claim typed-lowering provenance: {:?}",
            fallback.top_level.command_bindings,
        );
        assert!(
            fallback
                .top_level
                .instructions
                .iter()
                .any(|instruction| matches!(
                    instruction.op,
                    tcl_bytecode::Op::INVOKE_STK1 | tcl_bytecode::Op::INVOKE_STK4
                ))
        );

        // `llength` reaches bytecode as a Call, then its bytecode hook
        // specialises that exact shape. The later consumer must retain the
        // binding itself rather than inheriting one from lowering.
        let codegen_specialised = service
            .compile_for_profile("llength {a b}", profile)
            .unwrap();
        assert!(
            codegen_specialised
                .top_level
                .command_bindings
                .iter()
                .any(|binding| binding.name == "llength" && binding.identity == "llength"),
            "a codegen specialisation must retain its own exact binding: {:?}",
            codegen_specialised.top_level.command_bindings,
        );
    }

    #[test]
    fn profile_backed_service_follows_a_new_profiles_shared_registry() {
        let tcl90 = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let tcl86 = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        let service = BytecodeCompileService::for_profile(tcl86);
        let module = service
            .compile_for_profile("foreachLine line file.txt {}", tcl90)
            .unwrap();

        assert!(std::ptr::eq(module.profile, tcl90));
        assert!(
            module.top_level.command_bindings.iter().any(|binding| {
                binding.name == "foreachLine" && binding.identity == "foreachLine"
            })
        );
    }

    /// A service over a pack overlay is built only if the packs are
    /// installed; nothing builds one over a generation that is not there.
    #[test]
    fn a_service_for_an_uninstalled_overlay_is_not_built() {
        const OVERLAY: u64 = 0x0C5E_0001;
        let profile = tcl_dialect::DialectProfile::find("tcl9.0").expect("catalogue profile");
        assert_eq!(
            BytecodeCompileService::for_profile_with_overlay(profile, OVERLAY)
                .err()
                .expect("nothing installed the overlay"),
            OverlayMiss {
                environment: "tcl9.0".to_owned(),
                overlay: OVERLAY,
            }
        );
        assert!(
            BytecodeCompileService::for_profile_with_overlay(profile, 0).is_ok(),
            "no overlay is the plain profile service"
        );
    }

    /// A command only the overlay declares is a known command to a service
    /// built over it, whether it compiles for its own profile or is asked for
    /// another release's, and an unknown one to the plain service: the packs
    /// reach the compile through the very generation they were installed as.
    #[test]
    fn a_service_over_an_installed_overlay_compiles_its_commands() {
        const OVERLAY: u64 = 0x0C5E_0002;
        let profile = tcl_dialect::DialectProfile::find("tcl9.0").expect("catalogue profile");
        let installed = tcl_registry::registry_for_profile_with_overlay(profile, OVERLAY, |r| {
            let mut custom = r.get("llength").expect("llength spec").clone();
            custom.name = "overlay::length";
            custom.surface = None;
            r.insert(custom);
        });
        let known = |module: &tcl_bytecode::ModuleAsm| {
            module
                .top_level
                .command_bindings
                .iter()
                .any(|binding| binding.name == "overlay::length")
        };
        let source = "overlay::length {a b c}";

        let service = BytecodeCompileService::for_profile_with_overlay(profile, OVERLAY)
            .expect("installed, so the service is built");
        assert!(std::ptr::eq(
            service.registry.registry().expect("resolves").as_ref(),
            Arc::as_ptr(&installed)
        ));
        assert!(known(&service.compile(source).unwrap()));
        assert!(known(
            &service.compile_for_profile(source, profile).unwrap()
        ));

        let plain = BytecodeCompileService::for_profile(profile);
        assert!(
            !known(&plain.compile(source).unwrap()),
            "the plain service has never heard of it"
        );
    }

    /// The overlay is looked up at every compile, so a service built while
    /// its packs were installed declines each compile entry once the
    /// generation is gone, and names the overlay: it does not compile against
    /// the plain registry under the packs' name.
    #[test]
    fn a_service_whose_overlay_is_gone_declines_every_compile() {
        const OVERLAY: u64 = 0x0C5E_0003;
        let profile = tcl_dialect::DialectProfile::find("tcl9.0").expect("catalogue profile");
        let service = BytecodeCompileService {
            registry: RegistryTarget::Overlay {
                profile,
                overlay: OVERLAY,
            },
            config: LexerConfig::from_grammar(profile.grammar),
            profile: Some(profile),
            artifacts: None,
            file_artifacts: None,
        };
        let source = "set x 1";
        let script = ScriptCompileTarget {
            source,
            namespace: "",
            evaluation: CommandEvaluation::Compiled,
            procedures: ProcedureCompilation::WithScript,
        };
        let parameters = Vec::new();
        let procedure = ProcedureCompileTarget {
            source,
            parameters: &parameters,
            namespace: "",
        };
        let declined = |what: &str, result: Result<tcl_bytecode::ModuleAsm, CompileError>| {
            let CompileError(message) = result.err().unwrap_or_else(|| panic!("{what} compiled"));
            assert!(
                message.contains("0xc5e0003") && message.contains("tcl9.0"),
                "{what}: {message}"
            );
        };
        declined("compile", service.compile(source));
        declined("compile_traced", service.compile_traced(source));
        declined(
            "compile_for_profile",
            service.compile_for_profile(source, profile),
        );
        declined(
            "compile_traced_for_profile",
            service.compile_traced_for_profile(source, profile),
        );
        declined(
            "compile_script_for_profile",
            service.compile_script_for_profile(script, profile),
        );
        declined(
            "compile_plain_script_for_profile",
            service.compile_plain_script_for_profile(script, profile),
        );
        for dispatch in [ProcedureDispatch::Optimised, ProcedureDispatch::Plain] {
            declined(
                "compile_procedure_for_profile",
                service.compile_procedure_for_profile(procedure, profile, dispatch),
            );
        }
    }

    /// A module states the world its profile resolves to — environment,
    /// release, build, package floors — beside this build's ABI, intrinsic
    /// table and embedded library, whichever entry compiled it.
    #[test]
    fn a_module_states_the_world_it_was_compiled_for() {
        for (name, release) in [
            ("tcl8.4", "8.4"),
            ("tcl8.6", "8.6"),
            ("tcl9.0", "9.0"),
            ("f5-irules", "tmm"),
        ] {
            let profile = tcl_dialect::DialectProfile::find(name).expect("catalogue profile");
            let service = BytecodeCompileService::for_profile(profile);
            let expected = tcl_registry::model::runtime_context_for_profile(profile)
                .identity(&[], tcl_registry::intrinsic_table_hash());
            assert_eq!(expected.environment, name);
            assert_eq!(expected.release, release);
            assert_eq!(
                expected.abi_version,
                tcl_runtime_api::codegen_abi::CODEGEN_ABI_VERSION
            );
            assert_eq!(
                expected.embedded_stdlib_revision,
                tcl_runtime_api::manifest::EMBEDDED_STDLIB_REVISION
            );
            let parameters = Vec::new();
            let script = ScriptCompileTarget {
                source: "set x 1",
                namespace: "",
                evaluation: CommandEvaluation::Compiled,
                procedures: ProcedureCompilation::WithScript,
            };
            let procedure = ProcedureCompileTarget {
                source: "set x 1",
                parameters: &parameters,
                namespace: "",
            };
            for (what, module) in [
                ("compile", service.compile("set x 1")),
                (
                    "compile_for_profile",
                    service.compile_for_profile("set x 1", profile),
                ),
                ("compile_traced", service.compile_traced("set x 1")),
                (
                    "compile_plain_script_for_profile",
                    service.compile_plain_script_for_profile(script, profile),
                ),
                (
                    "compile_procedure_for_profile",
                    service.compile_procedure_for_profile(
                        procedure,
                        profile,
                        ProcedureDispatch::Optimised,
                    ),
                ),
            ] {
                let module = module.unwrap_or_else(|e| panic!("{name} {what}: {}", e.0));
                assert_eq!(module.manifest.as_deref(), Some(&expected), "{name} {what}");
            }
        }
    }

    #[test]
    fn runtime_script_command_plan_uses_the_requested_release_grammar() {
        let tcl84 = tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile();
        let tcl90 = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let service = BytecodeCompileService::for_profile(tcl90);
        let source = "set side 1; {*}{set x 2}";

        let old = service.script_command_plan_for_profile(source, tcl84);
        assert_eq!(&source[..old.complete_prefix_len], "set side 1; ");
        assert_eq!(
            old.fatal_tail
                .expect("8.4 rejects expansion syntax")
                .message,
            "extra characters after close-brace"
        );

        let current = service.script_command_plan_for_profile(source, tcl90);
        assert_eq!(current.complete_prefix_len, source.len());
        assert!(current.fatal_tail.is_none());
    }

    /// Two identical substitutions in one statement each carry the line they
    /// are written on, not that of the first copy.
    #[test]
    fn identical_substitutions_keep_their_own_lines() {
        let lines = |source: &str, op: tcl_bytecode::Op| -> Vec<u32> {
            let module = BytecodeCompileService::default().compile(source).unwrap();
            module.procedures["::s"]
                .instructions
                .iter()
                .filter(|instruction| instruction.op == op && instruction.nested_script_line != 0)
                .map(|instruction| instruction.nested_script_line)
                .collect()
        };
        let statement = lines(
            "proc s {} {\n  list [set z 1\np] [set z 1\np]\n}",
            tcl_bytecode::Op::EVAL_STK,
        );
        assert_eq!(statement, [2, 3]);
        let evaluated = lines(
            "proc s {} {\n  set y [list [set z 1\np] [set z 1\np]]\n}",
            tcl_bytecode::Op::EVAL_STK,
        );
        assert_eq!(evaluated, [2, 3]);

        let module = BytecodeCompileService::default()
            .compile("proc s {} {\n  set y [list [p {\n}] [p {\n}]]\n}")
            .unwrap();
        let mut stamped: Vec<u32> = module.procedures["::s"]
            .instructions
            .iter()
            .filter_map(|instruction| instruction.error_info_command.as_ref())
            .filter(|command| command.text == "p {\n}")
            .map(|command| command.line)
            .collect();
        stamped.dedup();
        assert_eq!(stamped, [2, 3]);
    }

    #[test]
    fn catch_keeps_its_binding_and_exact_replay_boundary_after_cfg_lowering() {
        let source = "proc p {} {mutate; catch {error x} msg; return $msg}";
        let catch_source = "catch {error x} msg";
        let module = BytecodeCompileService::default().compile(source).unwrap();
        let procedure = &module.procedures["::p"];

        assert!(
            procedure
                .command_bindings
                .iter()
                .any(|binding| { binding.name == "catch" && binding.identity == "catch" })
        );
        // The invoked `catch` has no `startCommand`, but keeps where it ends.
        assert!(procedure.instructions.iter().any(|instruction| {
            instruction.source_command_boundary.is_start()
                && instruction.source_cmd_text == catch_source
                && instruction
                    .command_end
                    .as_ref()
                    .is_some_and(|end| procedure.labels.contains_key(end))
        }));
    }

    #[test]
    fn nested_inline_bodies_retain_every_consumed_command_binding() {
        let module = BytecodeCompileService::default()
            .compile(
                "proc ret {} {return [expr {1 + 2}]}\n\
                 proc caught {} {set rc [catch {expr {1 + 2}} value]; list $rc $value}\n\
                 proc tried {} {set rc [catch {try {expr {1 + 2}} on error {m} {set m handled}} value]; list $rc $value}\n\
                 proc returning {} {set rc [catch {return value} result]; list $rc $result}\n\
                 proc erroring {} {set rc [catch {error boom} result]; list $rc $result}\n\
                 proc breaking {} {set rc [catch {break} result]; list $rc $result}\n\
                 proc continuing {} {set rc [catch {continue} result]; list $rc $result}",
            )
            .unwrap();

        for procedure in ["::ret", "::caught", "::tried"] {
            let bindings = &module.procedures[procedure].command_bindings;
            assert!(
                bindings
                    .iter()
                    .any(|binding| binding.name == "expr" && binding.identity == "expr"),
                "{procedure} lost its nested expr dependency: {bindings:?}",
            );
        }
        assert!(
            module.procedures["::tried"]
                .command_bindings
                .iter()
                .any(|binding| binding.name == "try" && binding.identity == "try"),
            "the catch-body try specialisation must retain its own dependency",
        );
        assert!(
            module.procedures["::tried"]
                .command_bindings
                .iter()
                .any(|binding| binding.name == "set" && binding.identity == "set"),
            "the directly-emitted try handler must retain its lowering dependency",
        );
        for (procedure, dependency) in [
            ("::returning", "return"),
            ("::erroring", "error"),
            ("::breaking", "break"),
            ("::continuing", "continue"),
        ] {
            let bindings = &module.procedures[procedure].command_bindings;
            assert!(
                bindings.iter().any(|binding| {
                    binding.name == dependency && binding.identity == dependency
                }),
                "{procedure} lost its {dependency} inline dependency: {bindings:?}",
            );
        }
    }

    #[test]
    fn structured_commands_after_a_generic_invoke_own_their_start_command() {
        let source = "set n 0; foo\n\
                      if {$n} {puts a}\n\
                      switch $n {1 {puts b}}\n\
                      for {set i 0} {$i < 1} {incr i} {puts c}\n\
                      for {} {$n} {} {puts d}\n\
                      while {$n} {if {$n} {puts e} else {puts f}}";
        let module = BytecodeCompileService::default().compile(source).unwrap();
        let markers: Vec<(&str, i32)> = module
            .top_level
            .instructions
            .iter()
            .filter(|instruction| instruction.op == tcl_bytecode::Op::START_CMD)
            .map(|instruction| {
                let count = match instruction.operands.get(1) {
                    Some(tcl_bytecode::Operand::Imm(count)) => *count,
                    _ => 0,
                };
                (instruction.source_cmd_text.as_str(), count)
            })
            .collect();
        // Tcl 9.0.4's startCommands for the same script, in order.
        assert_eq!(
            markers,
            [
                ("if {$n} {puts a}", 1),
                ("switch $n {1 {puts b}}", 1),
                ("for {set i 0} {$i < 1} {incr i} {puts c}", 2),
                ("incr i", 1),
                ("for {} {$n} {} {puts d}", 1),
                ("while {$n} {if {$n} {puts e} else {puts f}}", 1),
                ("if {$n} {puts e} else {puts f}", 1),
            ],
        );
    }

    #[test]
    fn entered_command_metadata_is_specialisation_scoped() {
        let service = BytecodeCompileService::default();
        let eligible = service.compile("set result [llength [mutate]]").unwrap();
        let generic = service.compile("set result [foo [mutate]]").unwrap();
        let wrong_arity = service
            .compile("set result [llength [mutate] extra]")
            .unwrap();
        let traced = service
            .compile_traced("set result [llength [mutate]]")
            .unwrap();

        let entered_names = |module: &tcl_bytecode::ModuleAsm| {
            module
                .top_level
                .instructions
                .iter()
                .filter_map(|instruction| {
                    instruction
                        .entered_command
                        .as_ref()
                        .map(|entered| entered.binding.name.clone())
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(entered_names(&eligible), ["llength".to_owned()]);
        assert!(entered_names(&generic).is_empty());
        assert!(entered_names(&wrong_arity).is_empty());
        assert!(entered_names(&traced).is_empty());
    }

    #[test]
    fn every_applicable_typed_codegen_hook_uses_entered_binding_metadata() {
        let cases = [
            ("lassign", "lassign {a b} a b"),
            // Keep const-foldable hooks dynamic: this test exercises the
            // entered-token codegen path, while fold provenance is covered by
            // the constant-substitution tests.
            ("llength", "llength $value"),
            ("lset", "lset value 0 x"),
            ("dict", "dict set value key x"),
            ("array", "array for {k v} value {}"),
            ("namespace", "namespace eval N {}"),
            ("append", "append value x"),
            ("lappend", "lappend value x"),
            ("unset", "unset value"),
            ("tailcall", "tailcall target"),
            ("concat", "concat $value b"),
            ("global", "global value"),
            ("upvar", "upvar 1 remote local"),
        ];
        let service = BytecodeCompileService::default();
        for (name, command) in cases {
            let module = service
                .compile(&format!(
                    "proc target {{}} {{}}; proc p {{}} {{set result [{command}]}}"
                ))
                .unwrap();
            let entered = module.procedures["::p"]
                .instructions
                .iter()
                .filter_map(|instruction| instruction.entered_command.as_ref())
                .find(|entered| entered.binding.name == name);
            assert_eq!(
                entered.map(|entered| entered.binding.identity.as_str()),
                Some(name),
                "{name} lost the applicability-probed entered binding"
            );
            assert!(
                module.procedures["::p"]
                    .command_bindings
                    .iter()
                    .any(|binding| binding.name == name && binding.identity == name),
                "{name} metadata was not retained as a function dependency"
            );
        }
    }

    #[test]
    fn inline_hooks_with_whole_unit_mutation_specialise_and_retain_binding() {
        let cases = [
            (
                "lrange",
                "lrange {a b c} 0 1",
                tcl_bytecode::Op::LIST_RANGE_IMM,
            ),
            ("linsert", "linsert {a b} 1 x", tcl_bytecode::Op::LREPLACE4),
        ];
        let service = BytecodeCompileService::default();
        for (name, command, expected_op) in cases {
            let module = service
                .compile(&format!(
                    "proc mutate {{}} {{rename {name} saved_{name}}}; \
                     proc p {{}} {{set result [{command}]}}"
                ))
                .unwrap();
            assert!(
                module.procedures["::p"]
                    .instructions
                    .iter()
                    .any(|instruction| instruction.op == expected_op),
                "{name} lost its inline specialisation"
            );
            assert!(
                module.procedures["::p"]
                    .command_bindings
                    .iter()
                    .any(|binding| binding.name == name && binding.identity == name),
                "{name} lost its runtime-validated command binding"
            );
            assert!(
                module.procedures["::p"]
                    .instructions
                    .iter()
                    .all(|instruction| {
                        !matches!(
                            instruction.op,
                            tcl_bytecode::Op::INVOKE_STK1 | tcl_bytecode::Op::INVOKE_STK4
                        )
                    }),
                "{name} unexpectedly fell back to generic dispatch"
            );
        }
    }

    #[test]
    fn return_expr_alias_retains_the_source_binding_identity() {
        let module = BytecodeCompileService::default()
            .compile("interp alias {} e {} expr; proc p {} {return [e {1 + 2}]}")
            .unwrap();
        assert!(
            module.procedures["::p"]
                .command_bindings
                .iter()
                .any(|binding| binding.name == "e" && binding.identity == "expr"),
            "a fused return dependency belongs to the alias source spelling: {:?}",
            module.procedures["::p"].command_bindings,
        );
    }

    #[test]
    fn cfg_edges_keep_ranges_but_are_not_runtime_recompile_sites() {
        let source = "if {[incr i] > 3} { proc continue {} {return -code break} }\ncontinue";
        let module = BytecodeCompileService::default().compile(source).unwrap();
        let edge = module
            .top_level
            .instructions
            .iter()
            .find(|instruction| {
                matches!(
                    instruction.op,
                    tcl_bytecode::Op::JUMP1 | tcl_bytecode::Op::JUMP4
                ) && instruction.source_span.is_some()
            })
            .expect("the if body has a source-mapped CFG edge");
        assert!(edge.source_cmd_text.is_empty());
        assert!(module.top_level.instructions.iter().any(|instruction| {
            instruction.source_cmd_text == "continue"
                && matches!(
                    instruction.op,
                    tcl_bytecode::Op::INVOKE_STK1 | tcl_bytecode::Op::INVOKE_STK4
                )
        }));
    }

    #[test]
    fn structured_heads_survive_cfg_consumption_as_binding_dependencies() {
        let module = BytecodeCompileService::default()
            .compile("eval {while {0} {}}")
            .unwrap();
        for name in ["eval", "while"] {
            assert!(
                module
                    .top_level
                    .command_bindings
                    .iter()
                    .any(|binding| binding.name == name && binding.identity == name),
                "missing {name:?} dependency: {:?}",
                module.top_level.command_bindings,
            );
        }
    }

    #[test]
    fn foreach_line_binding_dependency_follows_the_resolved_release_profile() {
        let tcl90 = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let tcl86 = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        let source = "foreachLine line file.txt {set seen $line}";

        let current = BytecodeCompileService::for_profile(tcl90)
            .compile(source)
            .unwrap();
        assert!(
            current.top_level.command_bindings.iter().any(|binding| {
                binding.name == "foreachLine" && binding.identity == "foreachLine"
            })
        );

        let legacy = BytecodeCompileService::for_profile(tcl86)
            .compile(source)
            .unwrap();
        assert!(
            legacy
                .top_level
                .command_bindings
                .iter()
                .all(|binding| binding.name != "foreachLine"),
            "an unavailable Tcl 9 command must not acquire an 8.6 binding: {:?}",
            legacy.top_level.command_bindings,
        );
    }

    #[test]
    fn inlining_preserves_callee_structured_bindings_through_cfg_and_codegen() {
        let source = "proc direct {enabled} {while {$enabled} {}}\n\
                      proc wrapped {enabled} {if {$enabled} {set seen 1}; return $enabled}\n\
                      direct 0\n\
                      wrapped 1\n\
                      set done 1";
        let registry = CommandRegistry::build_default();
        let lowered = crate::lowering::lower_to_ir_for_bytecode(source, &registry);
        let inlined = crate::inlining::inline_module(lowered, &registry);

        assert!(
            inlined.top_level.statements.iter().all(|statement| {
                !matches!(
                    statement,
                    crate::ir::Statement::Call { command, .. }
                        if command == "direct" || command == "wrapped"
                )
            }),
            "the regression must exercise both actual inline splices: {:?}",
            inlined.top_level.statements,
        );

        let cfg = build_cfg_codegen_with_registry(&inlined, false, &registry);
        let module = codegen_module(&cfg, &inlined, &registry);
        for name in ["while", "if"] {
            assert!(
                module
                    .top_level
                    .command_bindings
                    .iter()
                    .any(|binding| binding.name == name && binding.identity == name),
                "inlining dropped {name:?} before codegen: {:?}",
                module.top_level.command_bindings,
            );
        }
    }

    #[test]
    fn synthetic_structured_boundaries_have_the_exact_owning_command() {
        // `mutate` is an invoke, a compaction hazard: without one, 8.6+
        // compiles the body with no `startCommand` at all.
        let source = "set marker 1; if {1} {set marker 2}; proc p {} {mutate; set marker 1; foreach x {a} {if {1} {append marker $x}}; while {0} {}}";
        let module = BytecodeCompileService::default().compile(source).unwrap();
        let boundaries: Vec<&str> = module
            .top_level
            .instructions
            .iter()
            .chain(module.procedures["::p"].instructions.iter())
            .filter(|instruction| instruction.op == tcl_bytecode::Op::START_CMD)
            .map(|instruction| instruction.source_cmd_text.as_str())
            .collect();

        for expected in [
            "if {1} {set marker 2}",
            "foreach x {a} {if {1} {append marker $x}}",
            "if {1} {append marker $x}",
            "while {0} {}",
        ] {
            assert!(
                boundaries.contains(&expected),
                "missing boundary for {expected:?}: {boundaries:?}"
            );
        }
    }

    #[test]
    fn final_constant_if_boundary_keeps_its_replay_continuation() {
        let module = BytecodeCompileService::default()
            .compile("mutate; if {1} {set ::body_ran 1}")
            .unwrap();
        let boundary = module
            .top_level
            .instructions
            .iter()
            .find(|instruction| {
                instruction.op == tcl_bytecode::Op::START_CMD
                    && instruction.source_cmd_text == "if {1} {set ::body_ran 1}"
            })
            .expect("constant if has a runtime boundary");
        let tcl_bytecode::Operand::Label(label) = &boundary.operands[0] else {
            panic!("START_CMD continuation is a label: {boundary:?}");
        };
        assert!(
            module.top_level.labels.contains_key(label),
            "missing {label:?}: {:?}",
            module.top_level.labels
        );
    }

    #[test]
    fn proc_constant_if_boundary_has_one_tcl_shaped_owner_in_both_compile_paths() {
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let service = BytecodeCompileService::for_profile(profile);
        let body = "mutate; if {1} {set ::body_ran 1}";
        let if_source = "if {1} {set ::body_ran 1}";
        let static_module = service
            .compile_for_profile(&format!("proc p {{}} {{{body}}}"), profile)
            .unwrap();
        let parameters = Vec::new();
        let procedure_module = service
            .compile_procedure_for_profile(
                ProcedureCompileTarget {
                    source: body,
                    parameters: &parameters,
                    namespace: "",
                },
                profile,
                ProcedureDispatch::Optimised,
            )
            .unwrap();

        let static_proc = &static_module.procedures["::p"];
        let direct_proc = &procedure_module.top_level;
        for (path, procedure) in [("static", static_proc), ("direct", direct_proc)] {
            let owners: Vec<_> = procedure
                .instructions
                .iter()
                .filter(|instruction| {
                    instruction.op == tcl_bytecode::Op::START_CMD
                        && instruction.source_cmd_text == if_source
                })
                .collect();
            assert_eq!(owners.len(), 1, "{path} proc owners: {owners:?}");
            let [
                tcl_bytecode::Operand::Label(end),
                tcl_bytecode::Operand::Imm(count),
            ] = owners[0].operands.as_slice()
            else {
                panic!("{path} proc owner has wrong operands: {:?}", owners[0]);
            };
            assert_eq!(*count, 2, "{path} proc owner must count if + body");
            assert!(
                procedure.labels.contains_key(end),
                "{path} proc owner has no replay continuation {end:?}"
            );
            assert!(
                procedure.instructions.iter().all(|instruction| {
                    instruction.op != tcl_bytecode::Op::START_CMD
                        || instruction.source_cmd_text != "set ::body_ran 1"
                }),
                "{path} proc kept a nested marker under the owning if"
            );
        }

        let boundary_shape = |procedure: &tcl_bytecode::FunctionAsm| {
            procedure
                .instructions
                .iter()
                .filter(|instruction| instruction.op == tcl_bytecode::Op::START_CMD)
                .map(|instruction| {
                    (
                        instruction.source_cmd_text.clone(),
                        instruction.operands.get(1).cloned(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(boundary_shape(static_proc), boundary_shape(direct_proc));
    }

    #[test]
    fn proc_constant_if_owner_is_absent_without_an_earlier_generic_invoke() {
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let service = BytecodeCompileService::for_profile(profile);
        let cases = [
            "if {1} {set ::body_ran 1}; mutate",
            "set local 0; if {1} {set ::body_ran 1}",
        ];

        for body in cases {
            let static_module = service
                .compile_for_profile(&format!("proc p {{}} {{{body}}}"), profile)
                .unwrap();
            let parameters = Vec::new();
            let direct_module = service
                .compile_procedure_for_profile(
                    ProcedureCompileTarget {
                        source: body,
                        parameters: &parameters,
                        namespace: "",
                    },
                    profile,
                    ProcedureDispatch::Optimised,
                )
                .unwrap();
            for procedure in [&static_module.procedures["::p"], &direct_module.top_level] {
                assert!(
                    procedure.instructions.iter().all(|instruction| {
                        instruction.op != tcl_bytecode::Op::START_CMD
                            || instruction.source_cmd_text != "if {1} {set ::body_ran 1}"
                    }),
                    "unexpected owning if marker for {body:?}: {:?}",
                    procedure.instructions
                );
            }
        }
    }
}
