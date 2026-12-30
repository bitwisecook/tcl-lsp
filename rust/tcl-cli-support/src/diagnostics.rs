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

//! Standalone diagnostic producers shared by CLI and MCP hosts.

use std::collections::BTreeSet;
use std::sync::Arc;
use tcl_binding::declarations::WorkspaceClassDefs;
use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::{Analyser, AnalysisResult, Diagnostic};
use tcl_dialect::DialectProfile;
use tcl_ide_diagnostics::diagnostic_policy::{Directives, Finding, Policy, Report, apply};
use tcl_ide_diagnostics::diagnostic_report::brace_expr_hints;
use tcl_irules::run_all_checks;
use tcl_lexer::LexerConfig;
use tcl_optimiser::{Optimisation, optimise_unit};
use tcl_registry::facts::FactView;
use tcl_unit::compilation_unit::{CompilationUnit, UnitBuildOptions};
use tcl_unit::unit_scope::CallSiteEvidence;

/// One document as a surface without the salsa database analyses it.
#[derive(Debug, Clone, Copy)]
pub struct StandaloneDocument<'a> {
    /// The analysis form of the text (lone `\r` rewritten).
    pub source: &'a str,
    /// The document's path, for the analyser's file-scoped facts.
    pub file_path: Option<&'a str>,
    /// The document's dialect.
    pub dialect: &'static DialectProfile,
    /// The registry the surface resolved for the dialect.
    pub registry: FactView<'a>,
    /// `Analyser::with_pack_overlay`'s key.
    pub pack_overlay: u64,
    /// Cross-file call-site evidence, when the surface gathered any.
    pub external_call_sites: Option<&'a CallSiteEvidence>,
    /// The script encoding the text was decoded with
    /// ([`DecodeReport::encoding`](tcl_source_store::source_decode::DecodeReport)).
    pub script_encoding: tcl_cmd_core::encoding::ScriptEncoding,
    /// `Analyser::with_deferred_file_suppressions`: keep the findings a
    /// top-of-file directive names, for a policy that ignores or lists them.
    pub defer_file_suppressions: bool,
}

/// What the other documents of one program tell a [`StandaloneDocument`].
pub struct StandaloneWorkspace<'a> {
    /// The classes other documents write that this one can meet.
    pub class_defs: Option<Arc<WorkspaceClassDefs>>,
    /// Settles the analyser's findings against the other documents' commands.
    pub refine: &'a dyn Fn(&AnalysisResult, Vec<Diagnostic>) -> Vec<Diagnostic>,
}

/// What [`standalone_findings`] produced.
#[derive(Debug)]
pub struct StandaloneFindings {
    /// The analysis, whose directive map feeds the policy.
    pub analysis: AnalysisResult,
    /// The analyser's findings, the O111 hints over them
    /// ([`brace_expr_hints`]), then the compiler checks', converted.
    pub produced: Vec<Finding>,
    /// The actual unit shared by these producers; absence is terminal.
    unit: Option<Arc<CompilationUnit>>,
}

impl StandaloneFindings {
    /// Single-pass optimisation candidates from the unit that produced this
    /// document analysis. Source, complete input, grammar and command-store
    /// currency must still match; refusal returns no candidates. This does
    /// not rebuild from a dialect label or grant rewrite/execution authority.
    #[must_use]
    pub fn optimisation_candidates(&self, source: &str) -> Vec<Optimisation> {
        let Some(current) =
            tcl_ide_model::original_context::CurrentSourceContext::capture(source, &self.analysis)
        else {
            return Vec::new();
        };
        let Some(unit) = &self.unit else {
            return Vec::new();
        };
        let Some(input) = self.analysis.resolved_input.as_ref() else {
            return Vec::new();
        };
        let module = &unit.ir_module;
        if unit.source != source
            || module.source != tcl_lexer::SourceImage::document(source)
            || module.lexer_config != current.config()
            || module.dialect_profile != Some(input.unit_profile())
            || module.source_metadata_input.as_ref() != Some(input)
            || module.registry_snapshot.as_ref() != Some(&current.registry().snapshot())
        {
            return Vec::new();
        }
        // Enrich the retained source unit, preserving its independent entry
        // and original metadata. No source re-lowering occurs here.
        let unit = unit
            .as_ref()
            .clone()
            .with_interprocedural(current.registry(), Some(input.unit_profile()));
        optimise_unit(&unit, current.registry(), Some(input.unit_profile()))
    }
}

/// The analyser under `skip` — the policy's production skip — the O111
/// producer over its findings, and the compiler checks, over one
/// compilation unit.
///
/// The producers a surface without the salsa database runs itself, once,
/// so `tcl diag` and the MCP diagnostics tools run the same ones. It reads
/// no policy (rule 2 of `docs/design/compiler/diagnostic-policy.md`): the
/// skip is a producer input, as the analyser takes it, and the caller hands
/// the findings to [`document_report`](tcl_ide_diagnostics::diagnostic_report::document_report) and declares the skip there
/// ([`Report::declare_analyser_skip`](tcl_ide_diagnostics::diagnostic_policy::Report::declare_analyser_skip)).
///
/// One unit serves both producers, built with the document's own
/// environment grammar, the caller's cross-file evidence and the document's
/// stub declarations: the analyser's CFG/SSA tail would otherwise build its
/// own unit without the evidence, and its constant-branch findings (I230,
/// I231) would disagree with the checks'. A stubbed command's argument roles
/// reach both producers for the same reason.
#[must_use]
pub fn standalone_findings(
    doc: &StandaloneDocument<'_>,
    skip: &BTreeSet<DiagCode>,
) -> StandaloneFindings {
    analyse_document(doc, skip, IruleTarget::default(), None)
}

/// [`standalone_findings`] for one document of a program of several.
#[must_use]
pub fn standalone_findings_in_workspace(
    doc: &StandaloneDocument<'_>,
    skip: &BTreeSet<DiagCode>,
    workspace: Option<&StandaloneWorkspace<'_>>,
) -> StandaloneFindings {
    analyse_document(doc, skip, IruleTarget::default(), workspace)
}

/// Where an iRule runs, as far as the caller knows it.
#[derive(Debug, Clone, Copy, Default)]
pub struct IruleTarget<'a> {
    /// The BIG-IP release, such as `21.1.0.1`.
    pub bigip_version: Option<&'a str>,
    /// The module that owns the rule.
    pub module: Option<tcl_registry::f5::IruleModule>,
}

/// The findings of one iRule under the caller's policy, in the rule's own
/// coordinates. `show_suppressed` keeps the findings that a directive hides, so
/// that the caller can list them with their reason.
///
/// This has no check that needs the owning module; see
/// [`irule_source_report_for`].
#[must_use]
pub fn irule_source_report(
    source: &str,
    file_path: Option<&str>,
    bigip_version: Option<&str>,
    policy: &Policy,
    show_suppressed: bool,
    ignore_source_suppressions: bool,
) -> Report {
    let target = IruleTarget {
        bigip_version,
        module: None,
    };
    irule_source_report_for(
        source,
        file_path,
        target,
        policy,
        show_suppressed,
        ignore_source_suppressions,
    )
}

/// [`irule_source_report`] with the checks that depend on the module that owns
/// the rule.
#[must_use]
pub fn irule_source_report_for(
    source: &str,
    file_path: Option<&str>,
    target: IruleTarget<'_>,
    policy: &Policy,
    show_suppressed: bool,
    ignore_source_suppressions: bool,
) -> Report {
    let dialect = crate::environment::profile_for_dialect("f5-irules");
    let registry = crate::registry_for_dialect(dialect.name);
    let document = StandaloneDocument {
        source,
        file_path,
        dialect,
        registry: registry.facts(),
        pack_overlay: crate::spec_pack_key(dialect.name),
        external_call_sites: None,
        script_encoding: tcl_cmd_core::encoding::ScriptEncoding::default(),
        defer_file_suppressions: show_suppressed || ignore_source_suppressions,
    };
    let StandaloneFindings {
        analysis, produced, ..
    } = analyse_document(&document, &BTreeSet::new(), target, None);
    let directives = if ignore_source_suppressions {
        Directives::none()
    } else {
        Directives::from_analysis(&analysis, source)
    };
    apply(
        produced,
        &Policy {
            directives,
            ..policy.clone()
        },
    )
}

fn analyse_document(
    doc: &StandaloneDocument<'_>,
    skip: &BTreeSet<DiagCode>,
    target: IruleTarget<'_>,
    workspace: Option<&StandaloneWorkspace<'_>>,
) -> StandaloneFindings {
    // Read the document through its own image, so that a producer asking
    // whether that image is still this text is answered by address.
    let text = tcl_lexer::SourceImage::document(doc.source).shared_text();
    let doc = &StandaloneDocument {
        source: text.as_deref().unwrap_or(doc.source),
        ..*doc
    };
    let environment = tcl_registry::model::resolve_environment(doc.dialect.name);
    let context = match environment.context_registry(
        &tcl_registry::model::KeyedVersions::default(),
        doc.pack_overlay,
    ) {
        Ok(context) => context.with_command_store(doc.registry.snapshot().shared_registry()),
        Err(miss) => {
            let mut analysis = AnalysisResult::default();
            analysis.analysis_context_unavailable = Some(miss);
            return StandaloneFindings {
                analysis,
                produced: Vec::new(),
                unit: None,
            };
        }
    };
    let declared =
        tcl_binding::stubs::document_declared_surface(doc.source, doc.file_path, doc.dialect.name);
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        doc.dialect,
        doc.dialect,
        Arc::new(context),
        LexerConfig::for_file_grammar(doc.dialect.grammar),
    )
    .with_script_encoding(doc.script_encoding);
    let mut analyser =
        Analyser::with_disabled_diagnostics(skip.iter().map(ToString::to_string).collect())
            .with_rules(tcl_irules::rules())
            .with_file_path(doc.file_path.map(str::to_owned))
            .with_bigip_version(target.bigip_version.map(str::to_owned))
            .with_irule_module(target.module)
            .with_pack_overlay(doc.pack_overlay)
            .with_workspace_class_defs(workspace.and_then(|shared| shared.class_defs.clone()))
            .with_script_encoding(doc.script_encoding)
            .with_deferred_file_suppressions(doc.defer_file_suppressions)
            .with_resolved_input(input.clone());
    let settings = analyser.source_compilation_settings();
    let entry = tcl_binding::command_binding::SourceAnalysisEntry::for_supplied_source(
        doc.registry,
        &input,
        input.lexer_config(),
        Some(input.unit_profile()),
    );
    #[expect(
        clippy::arc_with_non_send_sync,
        reason = "the analyser override shares this exact unit within a single standalone call"
    )]
    let unit = Arc::new(
        CompilationUnit::build_with_analysis_input_and_source_settings(
            doc.source,
            UnitBuildOptions {
                registry: doc.registry,
                defer_top_level: false,
                config: input.lexer_config(),
                dialect: Some(input.unit_profile()),
                external_call_sites: doc.external_call_sites,
                declared_commands: Some(&declared),
            },
            Some(&entry),
            &input,
            &settings,
        ),
    );
    analyser.set_cu_override(Arc::clone(&unit));
    let analysis = analyser.analyse(doc.source, doc.dialect.name);
    let mut diagnostics = analysis.diagnostics.clone();
    if let Some(workspace) = workspace {
        diagnostics = (workspace.refine)(&analysis, diagnostics);
    }
    let mut produced: Vec<Finding> = diagnostics.into_iter().map(Finding::from).collect();
    let hints = brace_expr_hints(&produced);
    produced.extend(hints);
    produced.extend(
        run_all_checks(unit.as_ref(), doc.registry, Some(doc.dialect))
            .into_iter()
            .map(Finding::from),
    );
    StandaloneFindings {
        analysis,
        produced,
        unit: Some(unit),
    }
}
