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

//! Project-source dependency discovery for `tcl pkg discover`.
//!
//! Original Native discovery consumes the analyser's exact package keys and
//! requirement value producers. Manifest spelling is checked independently.
//! Optimiser-based text refinement belongs to explicitly selected lexical
//! advice and cannot reassign original Native operands by occurrence order.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use anyhow::Context;
use serde::Serialize;
use tcl_compiler::optimiser::optimise_source_multipass_admitting_with_analysis_input;
use tcl_compiler::optimiser::profiles::{OptimisationProfile, profile_to_disabled};
use tcl_diagnostics::analyser::Analyser;
use tcl_pkg::manifest::{ManifestAst, RequirementKind, append_manifest_requirement, load_manifest};
use tcl_pkg::version::{DependencyVersion, TclPackageRequirement};
use tcl_registry::dialects::{is_skipped_scan_dir, is_tcl_source};

use crate::cli::PkgCommon;

#[derive(Debug, Clone, Serialize)]
struct RequirementReport {
    name: Option<String>,
    minimum: Option<String>,
    requirements: Vec<Option<String>>,
    expression: String,
    version_expression: Option<String>,
    requirement_expressions: Vec<String>,
    file: String,
    line: usize,
    conditional: bool,
    control_flow: bool,
    exact: bool,
    resolution: &'static str,
    status: &'static str,
    reason: Option<String>,
    #[serde(skip)]
    dependency_version: Option<DependencyVersion>,
}

#[derive(Debug, Clone, Serialize)]
struct AddedRequirement {
    name: String,
    minimum: String,
    requirement: String,
}

#[derive(Debug, Serialize)]
struct DiscoveryOutput {
    manifest: String,
    scanned_files: usize,
    requirements: Vec<RequirementReport>,
    added: Vec<AddedRequirement>,
    warnings: Vec<String>,
}

struct ResolvedRequirement {
    name: Option<String>,
    minimum: Option<String>,
    requirements: Vec<Option<String>>,
    expression: String,
    version_expression: Option<String>,
    requirement_expressions: Vec<String>,
    conditional: bool,
    control_flow: bool,
    exact: bool,
    resolution: &'static str,
    line: usize,
}

/// Inputs for one `tcl pkg discover` invocation.
#[derive(Clone, Copy)]
pub struct DiscoverOptions<'a> {
    pub inputs: &'a [PathBuf],
    pub add: bool,
    pub recursive: bool,
    pub dialect: Option<&'a str>,
    pub common: &'a PkgCommon,
    pub manifest_path: &'a Path,
}

/// Run `tcl pkg discover`.
pub fn run(options: &DiscoverOptions<'_>) -> anyhow::Result<u8> {
    let DiscoverOptions {
        inputs,
        add,
        recursive,
        dialect,
        common,
        manifest_path,
    } = *options;
    let manifest = match load_manifest(manifest_path) {
        Ok(manifest) => manifest,
        Err(error) => {
            tcl_cli_support::errln!("error: {error}");
            return Ok(1);
        }
    };
    let project_dir = manifest_path
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let project_dir = std::fs::canonicalize(&project_dir).unwrap_or(project_dir);
    let roots = if inputs.is_empty() {
        vec![project_dir.clone()]
    } else {
        inputs.to_vec()
    };
    let source_paths = match collect_source_paths(&roots, recursive, manifest_path) {
        Ok(paths) => paths,
        Err(error) => {
            tcl_cli_support::errln!("error: {error:#}");
            return Ok(1);
        }
    };

    let explicit_dialect = tcl_cli_support::resolve_dialect(dialect)?;
    let documents = if source_paths.is_empty() {
        Vec::new()
    } else {
        tcl_cli_support::read_input_documents(&source_paths, &[], false)?
    };

    if add {
        for document in &documents {
            document.require_faithful_source()?;
        }
    }

    let declared: BTreeSet<String> = manifest
        .requires
        .iter()
        .chain(&manifest.dev_requires)
        .map(|requirement| requirement.name.clone())
        .collect();
    let (mut reports, warnings, scanned_files) = scan_documents(
        &documents,
        &project_dir,
        explicit_dialect,
        &manifest,
        &declared,
    );

    reports.sort_by(|left, right| {
        left.file
            .cmp(&right.file)
            .then(left.line.cmp(&right.line))
            .then_with(|| left.expression.cmp(&right.expression))
    });

    let additions = collect_additions(&reports);
    let added = if add && !additions.is_empty() {
        match append_requirements(manifest_path, &additions) {
            Ok(()) => additions,
            Err(error) => {
                tcl_cli_support::errln!("error: {error:#}");
                return Ok(1);
            }
        }
    } else {
        Vec::new()
    };

    let output = DiscoveryOutput {
        manifest: manifest_path.display().to_string(),
        scanned_files,
        requirements: reports,
        added,
        warnings,
    };
    render_output(&output, common.json, add)?;
    Ok(0)
}

fn scan_documents(
    documents: &[tcl_cli_support::InputDocument],
    project_dir: &Path,
    explicit_dialect: Option<&'static tcl_dialect::DialectProfile>,
    manifest: &ManifestAst,
    declared: &BTreeSet<String>,
) -> (Vec<RequirementReport>, Vec<String>, usize) {
    let mut reports = Vec::new();
    let mut warnings = Vec::new();
    let mut scanned_files = 0;

    for document in documents {
        if document.abstains_on_encoding() {
            warnings.push(format!(
                "{} is not UTF-8 text; package discovery skipped it",
                display_path(document.path.as_deref(), project_dir, &document.label)
            ));
            continue;
        }
        scanned_files += 1;
        let profile = document.effective_dialect(explicit_dialect);
        let registry = tcl_cli_support::registry_for_dialect(profile.name);
        let file = display_path(document.path.as_deref(), project_dir, &document.label);
        // A lone-CR document must scan the same reading `diag`/`opt` give it:
        // the raw form parses as one command under the lexer's treatment of a
        // bare `\r`, which would hide every `package require` after the first
        // line (#1953).
        let (requirements, warning) = discover_document_requirements(
            &document.analysis_source(),
            &file,
            profile,
            &registry,
            tcl_cli_support::spec_pack_key(profile.name),
        );
        warnings.extend(warning);
        for requirement in requirements {
            reports.push(classify(
                requirement,
                &file,
                manifest,
                declared,
                tcl_dialect::TclVersion::from_profile(profile),
            ));
        }
    }

    (reports, warnings, scanned_files)
}

fn render_output(output: &DiscoveryOutput, json: bool, add: bool) -> anyhow::Result<()> {
    if json {
        tcl_cli_support::outln!("{}", serde_json::to_string_pretty(output)?);
    } else {
        print_text(output, add);
    }
    Ok(())
}

fn discover_document_requirements(
    source: &str,
    file: &str,
    profile: &'static tcl_dialect::DialectProfile,
    registry: &tcl_registry::CommandRegistry,
    pack_overlay: u64,
) -> (Vec<ResolvedRequirement>, Option<String>) {
    let analysis = Analyser::new()
        .with_file_path(Some(file.to_owned()))
        .with_pack_overlay(pack_overlay)
        .analyse(source, profile.name);
    document_requirements_from_analysis(source, file, registry, &analysis)
}

/// Refine only the actual source owner's conditional package inventory.
fn document_requirements_from_analysis(
    source: &str,
    file: &str,
    registry: &tcl_registry::CommandRegistry,
    analysis: &tcl_diagnostics::analyser::AnalysisResult,
) -> (Vec<ResolvedRequirement>, Option<String>) {
    if tcl_binding::command_binding::body_report::current_analysis(source, analysis).is_none() {
        return (Vec::new(), None);
    }
    if !analysis.allows_lexical_declaration_advice() {
        return (original_document_requirements(source, analysis), None);
    }
    let Some(refined) = refine_document_analysis(source, file, registry, analysis) else {
        return (Vec::new(), None);
    };
    let original = analysis.package_requires.clone();
    let refined = refined.package_requires;

    let aligned = original.len() == refined.len()
        && original
            .iter()
            .zip(&refined)
            .all(|(raw, candidate)| raw.requirements.len() == candidate.requirements.len());
    let warning = (!aligned).then(|| {
        format!(
            "{file}: optimiser changed the package-require inventory; dynamic refinement was skipped"
        )
    });
    let refined = aligned.then_some(refined);

    let requirements = original
        .into_iter()
        .enumerate()
        .map(|(index, raw)| {
            let candidate = refined
                .as_ref()
                .and_then(|items| items.get(index))
                .unwrap_or(&raw);
            let raw_name = static_word(&raw.name);
            let refined_name = static_word(&candidate.name);
            let raw_requirements = raw.requirements.clone();
            let refined_requirements = &candidate.requirements;
            let requirements: Vec<Option<String>> = raw_requirements
                .iter()
                .enumerate()
                .map(|(requirement_index, requirement)| {
                    static_word(requirement).or_else(|| {
                        refined_requirements
                            .get(requirement_index)
                            .and_then(|requirement| static_word(requirement))
                    })
                })
                .collect();
            let name = raw_name.clone().or(refined_name);
            let minimum = match requirements.as_slice() {
                [] => Some("0.0.1".to_owned()),
                [Some(requirement)] => Some(requirement.clone()),
                _ => None,
            };
            let unresolved = name.is_none() || requirements.iter().any(Option::is_none);
            let optimised_resolution = !unresolved
                && (raw_name.is_none()
                    || raw_requirements
                        .iter()
                        .any(|requirement| static_word(requirement).is_none())
                    || name.as_deref() != raw_name.as_deref()
                    || requirements
                        .iter()
                        .zip(&raw_requirements)
                        .any(|(resolved, raw)| resolved.as_deref() != Some(raw.as_str())));
            ResolvedRequirement {
                name,
                minimum,
                requirements,
                expression: raw.name,
                version_expression: raw.version,
                requirement_expressions: raw_requirements,
                conditional: raw.conditional,
                control_flow: raw.control_flow,
                exact: raw.exact,
                resolution: if unresolved {
                    "unresolved"
                } else if optimised_resolution {
                    "optimiser"
                } else {
                    "literal"
                },
                line: line_number(source, raw.range.start()),
            }
        })
        .collect();
    (requirements, warning)
}

/// Each rewritten image is analysed with the complete retained input. A Native
/// entry from the original image cannot cross this source-only refinement.
fn refine_document_analysis(
    source: &str,
    file: &str,
    registry: &tcl_registry::CommandRegistry,
    analysis: &tcl_diagnostics::analyser::AnalysisResult,
) -> Option<tcl_diagnostics::analyser::AnalysisResult> {
    tcl_binding::command_binding::body_report::current_analysis(source, analysis)?;
    let input = analysis.resolved_input.as_ref()?;
    tcl_binding::registry_invocation::InvocationMetadataContext::for_source_input(
        registry.facts(),
        input,
        input.lexer_config(),
        Some(input.unit_profile()),
    )?;
    if !analysis.allows_lexical_declaration_advice() {
        return None;
    }
    // The existing Standard policy preserves the ordered require inventory.
    let disabled: HashSet<String> = profile_to_disabled(OptimisationProfile::Standard)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let (optimised, _, _) = optimise_source_multipass_admitting_with_analysis_input(
        source,
        registry.facts(),
        Some(input),
        OptimisationProfile::Standard.max_iterations(),
        |_, candidates| {
            candidates
                .into_iter()
                .filter(|candidate| !disabled.contains(candidate.code.as_str()))
                .collect()
        },
    );
    let refined = Analyser::new()
        .with_file_path(Some(file.to_owned()))
        .with_resolved_input(input.clone())
        .analyse(&optimised, input.analyser_profile().name);
    tcl_binding::command_binding::body_report::current_analysis(&optimised, &refined)?;
    Some(refined)
}

fn original_document_requirements(
    source: &str,
    analysis: &tcl_diagnostics::analyser::AnalysisResult,
) -> Vec<ResolvedRequirement> {
    let Some(config) = analysis.body_lexer_config else {
        return Vec::new();
    };
    if !analysis.matches_original_source_image(&tcl_lexer::SourceImage::document(source), config)
        || analysis.resolved_registry().is_none()
    {
        return Vec::new();
    }
    analysis.package_requires.iter().map(|raw| {
        let name = raw.original_name.as_ref().and_then(|name| name.key().manifest_atom(config));
        let policy = raw.original_name.as_ref().map(|name| name.input().policy());
        let requirements:Vec<_>=(0..raw.original_requirements.len()).map(|ordinal| {
            let input=raw.original_requirements.get(ordinal)?.as_ref()?;
            if Some(input.policy()) != policy { return None; }
            match input {
                tcl_binding::signature_scan::scope::SignatureSourceNameInput::OriginalWord(_)
                | tcl_binding::signature_scan::scope::SignatureSourceNameInput::OriginalValue(_) => {}
                tcl_binding::signature_scan::scope::SignatureSourceNameInput::OriginalVariableRoot(_)
                | tcl_binding::signature_scan::scope::SignatureSourceNameInput::OriginalLogicalListField(_) => return None,
            }
            let value=std::str::from_utf8(input.bytes()).ok()?;
            (value.is_ascii() && manifest_atom(value)).then(||value.to_owned())
        }).collect();
        let minimum=match requirements.as_slice() { []=>Some("0.0.1".to_owned()),[Some(value)]=>Some(value.clone()),_=>None };
        let unresolved=name.is_none() || requirements.iter().any(Option::is_none);
        let produced=raw.original_name.as_ref().is_some_and(|name|name.input().original_word_key().is_none())
            || raw.original_requirements.iter().flatten().any(|input|input.original_word_key().is_none());
        ResolvedRequirement { name,minimum,requirements,expression:raw.name.clone(),version_expression:raw.version.clone(),requirement_expressions:raw.requirements.clone(),conditional:raw.conditional,control_flow:raw.control_flow,exact:raw.exact,resolution:if unresolved {"unresolved"} else if produced {"original-value"} else {"literal"},line:line_number(source,raw.range.start()) }
    }).collect()
}

fn classify(
    requirement: ResolvedRequirement,
    file: &str,
    manifest: &ManifestAst,
    declared: &BTreeSet<String>,
    release: Option<tcl_dialect::TclVersion>,
) -> RequirementReport {
    let mut report = RequirementReport {
        name: requirement.name,
        minimum: requirement.minimum,
        requirements: requirement.requirements,
        expression: requirement.expression,
        version_expression: requirement.version_expression,
        requirement_expressions: requirement.requirement_expressions,
        file: file.to_owned(),
        line: requirement.line,
        conditional: requirement.conditional,
        control_flow: requirement.control_flow,
        exact: requirement.exact,
        resolution: requirement.resolution,
        status: "candidate",
        reason: None,
        dependency_version: None,
    };

    let Some(name) = report.name.as_deref() else {
        report.status = "unresolved";
        report.reason = Some("package name is not statically resolvable".to_owned());
        return report;
    };
    if !manifest_atom(name) {
        report.status = "unresolved";
        report.reason = Some("resolved name cannot be represented safely in tclpkg.tcl".to_owned());
        return report;
    }
    if name == "Tcl" {
        report.status = "runtime";
        report.reason = Some("core Tcl is represented by the manifest's tcl directive".to_owned());
        return report;
    }
    if name == manifest.name {
        report.status = "self";
        report.reason = Some("the project cannot depend on itself".to_owned());
        return report;
    }
    if declared.contains(name) {
        report.status = "declared";
        report.reason = Some("already present in require or dev-require".to_owned());
        return report;
    }
    if report.conditional {
        report.status = "review";
        report.reason = Some(
            "guarded requirement may be an optional dependency; add it explicitly if needed"
                .to_owned(),
        );
        return report;
    }
    if report.control_flow {
        report.status = "review";
        report.reason = Some(
            "requirement is inside skippable or repeatable control flow; add it explicitly if needed"
                .to_owned(),
        );
        return report;
    }
    let Some(requirements) = report
        .requirements
        .iter()
        .cloned()
        .collect::<Option<Vec<_>>>()
    else {
        report.status = "unresolved";
        report.reason = Some("version requirement is not statically resolvable".to_owned());
        return report;
    };
    let dependency = if requirements.is_empty() && !report.exact {
        DependencyVersion::parse("0.0.1")
    } else {
        TclPackageRequirement::new(requirements, report.exact, release).map(DependencyVersion::Tcl)
    };
    match dependency {
        Ok(DependencyVersion::Tcl(requirement)) => {
            report.minimum = requirement
                .candidates()
                .min_by(|left, right| {
                    tcl_dialect::compare_versions_for(left, right, tcl_dialect::TclVersion::V9_1)
                })
                .map(ToOwned::to_owned);
            report.dependency_version = Some(DependencyVersion::Tcl(requirement));
        }
        Ok(dependency) => report.dependency_version = Some(dependency),
        Err(error) => {
            report.status = "unresolved";
            report.reason = Some(error.to_string());
        }
    }
    report
}

fn collect_additions(reports: &[RequirementReport]) -> Vec<AddedRequirement> {
    let mut additions = BTreeMap::new();
    for report in reports.iter().filter(|report| report.status == "candidate") {
        let (Some(name), Some(minimum), Some(dependency)) =
            (&report.name, &report.minimum, &report.dependency_version)
        else {
            continue;
        };
        let requirement = dependency.to_string();
        additions
            .entry((name.clone(), requirement.clone()))
            .or_insert_with(|| AddedRequirement {
                name: name.clone(),
                minimum: minimum.clone(),
                requirement,
            });
    }
    additions.into_values().collect()
}

fn append_requirements(path: &Path, additions: &[AddedRequirement]) -> anyhow::Result<()> {
    let original = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read manifest {}", path.display()))?;
    let mut proposed = original;
    for addition in additions {
        proposed = append_manifest_requirement(
            &proposed,
            Some(&path.to_string_lossy()),
            &addition.name,
            &addition.requirement,
            None,
            RequirementKind::Runtime,
        )
        .context("discovered requirements would produce an invalid manifest")?;
    }
    std::fs::write(path, proposed)
        .with_context(|| format!("cannot update manifest {}", path.display()))
}

fn print_text(output: &DiscoveryOutput, add: bool) {
    tcl_cli_support::outln!(
        "Scanned {} Tcl source file(s); found {} package requirement(s).",
        output.scanned_files,
        output.requirements.len()
    );
    for requirement in &output.requirements {
        let name = requirement
            .name
            .as_deref()
            .unwrap_or(requirement.expression.as_str());
        let operand = requirement
            .dependency_version
            .as_ref()
            .map(ToString::to_string);
        let version = operand
            .as_deref()
            .or(requirement.minimum.as_deref())
            .unwrap_or("?");
        tcl_cli_support::outln!(
            "  {name} {version}  [{}; {}]  {}:{}",
            requirement.status,
            requirement.resolution,
            requirement.file,
            requirement.line
        );
        if let Some(reason) = &requirement.reason {
            tcl_cli_support::outln!("    {reason}");
        }
    }
    for warning in &output.warnings {
        tcl_cli_support::errln!("warning: {warning}");
    }
    if !output.added.is_empty() {
        tcl_cli_support::outln!("Added to {}:", output.manifest);
        for requirement in &output.added {
            tcl_cli_support::outln!("  {} {}", requirement.name, requirement.requirement);
        }
        tcl_cli_support::outln!("Run 'tcl pkg install' to resolve and update tclpkg.lock.");
    } else if add {
        tcl_cli_support::outln!("No safe undeclared requirements to add.");
    } else if output
        .requirements
        .iter()
        .any(|requirement| requirement.status == "candidate")
    {
        tcl_cli_support::outln!("Run 'tcl pkg discover --add' to add safe findings.");
    }
    if output
        .requirements
        .iter()
        .any(|requirement| matches!(requirement.status, "review" | "unresolved"))
    {
        tcl_cli_support::outln!("Use 'tcl pkg add NAME VERSION' for review-needed dependencies.");
    }
}

fn static_word(word: &str) -> Option<String> {
    (!tcl_compiler::naming::is_dynamic_word(word)).then(|| word.to_owned())
}

fn manifest_atom(value: &str) -> bool {
    !value.is_empty()
        && !value.chars().any(|character| {
            character.is_whitespace()
                || character.is_control()
                || matches!(
                    character,
                    ';' | '$' | '[' | ']' | '{' | '}' | '"' | '\\' | '#'
                )
        })
}

fn line_number(source: &str, offset: u32) -> usize {
    source
        .get(
            ..usize::try_from(offset)
                .unwrap_or(source.len())
                .min(source.len()),
        )
        .map_or(1, |prefix| {
            prefix.bytes().filter(|byte| *byte == b'\n').count() + 1
        })
}

fn display_path(path: Option<&Path>, project_dir: &Path, fallback: &str) -> String {
    path.and_then(|path| path.strip_prefix(project_dir).ok())
        .filter(|path| !path.as_os_str().is_empty())
        .map_or_else(|| fallback.to_owned(), |path| path.display().to_string())
}

fn collect_source_paths(
    roots: &[PathBuf],
    recursive: bool,
    manifest_path: &Path,
) -> anyhow::Result<Vec<PathBuf>> {
    let manifest = std::fs::canonicalize(manifest_path).unwrap_or_else(|_| manifest_path.into());
    let mut paths = BTreeSet::new();
    for root in roots {
        collect_source_path(root, recursive, true, &manifest, &mut paths)?;
    }
    Ok(paths.into_iter().collect())
}

fn collect_source_path(
    path: &Path,
    recursive: bool,
    explicit: bool,
    manifest_path: &Path,
    paths: &mut BTreeSet<PathBuf>,
) -> anyhow::Result<()> {
    let metadata = std::fs::symlink_metadata(path)
        .with_context(|| format!("cannot inspect source input {}", path.display()))?;
    if metadata.file_type().is_symlink() {
        return Ok(());
    }
    if metadata.is_file() {
        if !is_tcl_source(path) {
            if explicit {
                anyhow::bail!("unsupported source file: {}", path.display());
            }
            return Ok(());
        }
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if canonical != manifest_path {
            paths.insert(canonical);
        }
        return Ok(());
    }
    if !metadata.is_dir() {
        anyhow::bail!("unsupported source input: {}", path.display());
    }

    let mut entries = std::fs::read_dir(path)
        .with_context(|| format!("cannot read source directory {}", path.display()))?
        .collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(std::fs::DirEntry::path);
    for entry in entries {
        let child = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            // Installed and vendored dependencies do not declare the
            // root project's direct requirements.
            if !recursive
                || is_skipped_scan_dir(&child)
                || child
                    .file_name()
                    .is_some_and(|name| name == "lib" || name == "vendor")
            {
                continue;
            }
            collect_source_path(&child, true, false, manifest_path, paths)?;
        } else if file_type.is_file() {
            collect_source_path(&child, false, false, manifest_path, paths)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_scan_agrees_with_check_and_keeps_manifest_purpose() {
        let fixture = tcl_test_support::fixture::WorkspaceScan::new();
        let roots = [fixture.root().to_path_buf()];
        let mut check = tcl_cli_support::read_input_documents(&roots, &[], true)
            .unwrap()
            .into_iter()
            .map(|document| document.path.unwrap())
            .collect::<Vec<_>>();
        check.sort();
        assert_eq!(check, fixture.expected_sources());
        let manifest = fixture.root().join("src/tclpkg.tcl");
        let discovered = collect_source_paths(&roots, true, &manifest).unwrap();
        let excluded = [
            manifest,
            fixture.root().join("lib/installed.tcl"),
            fixture.root().join("vendor/vendored.tcl"),
        ];
        check.retain(|path| !excluded.contains(path));
        assert_eq!(discovered, check);
    }

    fn package_source_registry() -> std::sync::Arc<tcl_registry::CommandRegistry> {
        let mut registry = tcl_registry::CommandRegistry::build_default();
        let mut descriptor = registry.get("package").unwrap().clone();
        descriptor.name = "source_package";
        descriptor.surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
        registry.insert(descriptor);
        std::sync::Arc::new(registry)
    }

    fn package_source_analysis(
        source: &str,
        environment: &str,
        registry: std::sync::Arc<tcl_registry::CommandRegistry>,
    ) -> tcl_diagnostics::analyser::AnalysisResult {
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let mut config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
        config.strict_quoting = true;
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::new(
                tcl_registry::model::ingress::resolve_environment(environment)
                    .default_context_registry()
                    .with_command_store(registry),
            ),
            config,
        );
        let analysis = Analyser::new()
            .with_resolved_input(input)
            .with_file_path(Some("main.tcl".into()))
            .analyse(source, profile.name);
        assert!(analysis.allows_lexical_declaration_advice());
        analysis
    }

    #[test]
    fn original_package_refinement_keeps_pack_input_availability_and_full_lexer() {
        crate::install_surfaces();
        // naming.package.original-manifest-source-advice
        // docs/design/analysis/name-resolution-proofs/original-package-manifest-source-advice.md
        let source = "source_package require json {1.2}";
        let registry = package_source_registry();
        for environment in ["tcl8.6", "tcl9.0"] {
            let analysis = package_source_analysis(source, environment, registry.clone());
            assert_eq!(analysis.package_requires.len(), 1);
            let refined = refine_document_analysis(source, "main.tcl", &registry, &analysis)
                .expect("current complete source input through actual multipass refinement");
            assert_eq!(refined.resolved_input, analysis.resolved_input);
            assert_eq!(refined.body_lexer_config, analysis.body_lexer_config);
            assert_eq!(refined.package_requires.len(), 1);
            assert_eq!(refined.package_requires[0].name, "json");
            assert!(
                tcl_binding::command_binding::body_report::current_analysis(source, &refined)
                    .is_some()
            );
            let (requirements, warning) =
                document_requirements_from_analysis(source, "main.tcl", &registry, &analysis);
            assert!(warning.is_none());
            assert_eq!(requirements.len(), 1);
            assert_eq!(requirements[0].name.as_deref(), Some("json"));
            assert_eq!(requirements[0].requirements, [Some("1.2".into())]);
            assert_eq!(requirements[0].line, 1);
        }
        let older = package_source_analysis(source, "tcl8.4", registry.clone());
        assert_eq!(
            older.package_requires,
            [] as [tcl_binding::signature_scan::types::SignaturePackageRequire; 0]
        );
        assert!(
            document_requirements_from_analysis(source, "main.tcl", &registry, &older)
                .0
                .is_empty()
        );
    }

    #[test]
    fn original_package_refinement_refuses_missing_foreign_stale_and_unavailable_owners() {
        crate::install_surfaces();
        // naming.package.original-manifest-source-advice
        // docs/design/analysis/name-resolution-proofs/original-package-manifest-source-advice.md
        let source = "source_package require json {1.2}";
        let registry = package_source_registry();
        let analysis = package_source_analysis(source, "tcl8.6", registry.clone());
        assert!(
            !document_requirements_from_analysis(source, "main.tcl", &registry, &analysis)
                .0
                .is_empty()
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert_ne!(
            missing.package_requires,
            [] as [tcl_binding::signature_scan::types::SignaturePackageRequire; 0]
        );
        let mut stale = analysis.clone();
        stale.body_lexer_config.as_mut().unwrap().strict_quoting ^= true;
        let mut foreign = analysis.clone();
        foreign.resolved_input =
            package_source_analysis(source, "tcl9.0", registry.clone()).resolved_input;
        let mut unavailable = analysis.clone();
        unavailable.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
            environment: "tcl8.6".into(),
            overlay: u64::MAX - 406,
        });
        for refused in [&missing, &stale, &foreign, &unavailable] {
            assert!(refine_document_analysis(source, "main.tcl", &registry, refused).is_none());
            assert!(
                document_requirements_from_analysis(source, "main.tcl", &registry, refused)
                    .0
                    .is_empty()
            );
        }
        let other = tcl_registry::CommandRegistry::build_default();
        assert!(refine_document_analysis(source, "main.tcl", &other, &analysis).is_none());
        assert!(refine_document_analysis("# replaced", "main.tcl", &registry, &analysis).is_none());
        assert!(refine_document_analysis(source, "main.tcl", &registry, &analysis).is_some());
        let shadowed = "proc source_package args {}; source_package require json {1.2}";
        let owner = package_source_analysis(shadowed, "tcl8.6", registry.clone());
        assert!(
            document_requirements_from_analysis(shadowed, "main.tcl", &registry, &owner)
                .0
                .is_empty()
        );
    }

    #[test]
    fn additions_retain_each_distinct_source_constraint() {
        let reports = [
            report("json", "1.2"),
            report("json", "1.10"),
            report("json", "1.10b1"),
            report("http", "2.9"),
        ];
        let additions = collect_additions(&reports);
        assert_eq!(
            additions
                .iter()
                .map(|row| (row.name.as_str(), row.requirement.as_str()))
                .collect::<Vec<_>>(),
            [
                ("http", "-tcl 2.9"),
                ("json", "-tcl 1.10"),
                ("json", "-tcl 1.10b1"),
                ("json", "-tcl 1.2")
            ]
        );
    }

    #[test]
    fn appended_discovery_requirements_preserve_original_source_and_refuse_partial_edits() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "tcl-discover-append-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("tclpkg.tcl");
        let original = "package demo\r\nversion 1.0\r\n# retain trailing bytes\r\n\r\n";
        std::fs::write(&path, original).unwrap();
        let additions = collect_additions(&[report("json::write", "1.2"), report("tls", "1.7")]);
        append_requirements(&path, &additions).unwrap();
        let edited = std::fs::read_to_string(&path).unwrap();
        assert!(edited.starts_with(original));
        assert_eq!(
            load_manifest(&path)
                .unwrap()
                .requires
                .iter()
                .map(|row| row.version.to_string())
                .collect::<Vec<_>>(),
            ["-tcl 1.2", "-tcl 1.7"],
        );
        let parsed = load_manifest(&path).unwrap();
        assert_eq!(
            parsed
                .requires
                .iter()
                .map(|row| row.name.as_str())
                .collect::<Vec<_>>(),
            ["json::write", "tls"]
        );
        std::fs::write(&path, original).unwrap();
        let mut refused = additions;
        refused.push(AddedRequirement {
            name: "zzz".to_owned(),
            minimum: "1.0".to_owned(),
            requirement: "1.0; require injected 9.0".to_owned(),
        });
        assert!(append_requirements(&path, &refused).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn unsafe_manifest_atoms_are_rejected() {
        assert!(manifest_atom("json::write"));
        assert!(!manifest_atom("$package"));
        assert!(!manifest_atom("two words"));
        assert!(!manifest_atom("bad;command"));
    }

    fn report(name: &str, minimum: &str) -> RequirementReport {
        RequirementReport {
            name: Some(name.to_owned()),
            minimum: Some(minimum.to_owned()),
            requirements: vec![Some(minimum.to_owned())],
            expression: name.to_owned(),
            version_expression: Some(minimum.to_owned()),
            requirement_expressions: vec![minimum.to_owned()],
            file: "main.tcl".to_owned(),
            line: 1,
            conditional: false,
            control_flow: false,
            exact: false,
            resolution: "literal",
            status: "candidate",
            reason: None,
            dependency_version: Some(DependencyVersion::Tcl(
                TclPackageRequirement::new(vec![minimum.to_owned()], false, None).unwrap(),
            )),
        }
    }
    #[test]
    fn original_package_discovery_ignores_reporting_values_and_refuses_stale_or_opaque_manifest_names()
     {
        crate::install_surfaces();
        // Implementation contract: naming.package.original-manifest-source-advice
        // docs/design/analysis/name-resolution-proofs/original-package-manifest-source-advice.md
        let source = r"package require {json::write} {1.2}";
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        let raw = analysis.package_requires.first_mut().unwrap();
        raw.name = "$fake".to_owned();
        raw.version = Some("$fake".to_owned());
        raw.requirements[0] = "$fake".to_owned();
        let rows = original_document_requirements(source, &analysis);
        assert_eq!(rows[0].name.as_deref(), Some("json::write"));
        assert_eq!(rows[0].requirements, [Some("1.2".to_owned())]);
        assert!(
            original_document_requirements(&format!("# changed\n{source}"), &analysis).is_empty()
        );
        for source in [
            r"package require p\uD800 1.2",
            r"package require p\u0000tail 1.2",
            r"package require {$package} {1.2}",
            r"package require json {$version}",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let rows = original_document_requirements(source, &analysis);
            assert!(
                rows.iter()
                    .all(|row| row.name.is_none() || row.requirements.iter().any(Option::is_none))
            );
        }
        let source = r"package require json {1.2}";
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        analysis.body_lexer_config.as_mut().unwrap().strict_quoting ^= true;
        assert!(original_document_requirements(source, &analysis).is_empty());
    }

    #[test]
    fn original_package_requirement_values_keep_actual_option_ordinals_and_unknowns() {
        crate::install_surfaces();
        // Implementation contract: naming.package.original-manifest-source-advice
        // docs/design/analysis/name-resolution-proofs/original-package-manifest-source-advice.md
        // `-exact` takes one version: with more, Tcl 8.5.19, 8.6.18 and 9.0.4
        // answer `wrong # args: should be "package require ?-exact? package
        // ?requirement ...?"`. So the option's ordinal and the several
        // requirements are two documents, both under Tcl 8.6.
        let exact = r"package require -exact json {1.2}";
        let analysis = Analyser::new().analyse(exact, "tcl8.6");
        let raw = analysis.package_requires.first().unwrap();
        assert!(raw.exact);
        assert_eq!(raw.original_requirements.len(), 1);
        assert_eq!(
            raw.original_requirements[0].as_ref().unwrap().bytes(),
            b"1.2"
        );

        let source = r"package require json {1.2} {2.0} $unknown";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let raw = analysis.package_requires.first().unwrap();
        assert!(!raw.exact);
        assert_eq!(raw.original_requirements.len(), 3);
        assert_eq!(
            raw.original_requirements[0].as_ref().unwrap().bytes(),
            b"1.2"
        );
        assert_eq!(
            raw.original_requirements[1].as_ref().unwrap().bytes(),
            b"2.0"
        );
        assert!(raw.original_requirements[2].is_none());
        let scan = tcl_binding::signature_scan::extract_signatures(
            source,
            analysis.resolved_registry().unwrap(),
        );
        let scanned = scan.package_requires.first().unwrap();
        assert_eq!(scanned.original_requirements.len(), 3);
        assert_eq!(
            scanned.original_requirements[0].as_ref().unwrap().bytes(),
            b"1.2"
        );
        assert!(scanned.original_requirements[2].is_none());
    }
}
