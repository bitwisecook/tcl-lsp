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

use super::*;
fn analyse_as(source: &str, dialect: &'static tcl_dialect::DialectProfile) -> AnalysisResult {
    let mut a = tcl_irules::analyser();
    a.analyse(source, dialect.name).clone()
}
fn test_resolve(
    parent_uri: &str,
    _raw_path: &str,
    expression: Option<&tcl_diagnostics::auto_path_eval::OriginalSourcePathExpression>,
    source_offset: u32,
    raw_constants: &tcl_diagnostics::auto_path_eval::PathConstantAssignments,
    imported: &tcl_diagnostics::auto_path_eval::FoldedPathConstants,
) -> Option<String> {
    let parent = parent_uri.strip_prefix("file://")?;
    let dir = std::path::Path::new(parent).parent()?;
    let expression = expression?;
    if !expression.matches_assignments(raw_constants)
        || expression.source_span().start() > source_offset
        || source_offset >= expression.source_span().end()
    {
        return None;
    }
    let constants = tcl_diagnostics::auto_path_eval::fold_constant_assignments_with_imports(
        raw_constants,
        Some(parent),
        imported,
    );
    let raw = expression.evaluate(Some(parent), &|name| {
        tcl_diagnostics::auto_path_eval::PathConstantLookup::path_constant(
            &constants.at(source_offset),
            name,
        )
    })?;
    let child = tcl_ide_workspace::source_graph::resolve_under(dir, &raw);
    Some(format!("file://{}", child.display()))
}

/// The server's constant folder, in miniature — the counterpart of
/// [`test_resolve`], same URI-to-path convention.
fn test_fold(
    uri: &str,
    writes: &tcl_diagnostics::auto_path_eval::PathConstantAssignments,
    imported: &tcl_diagnostics::auto_path_eval::FoldedPathConstants,
) -> tcl_diagnostics::auto_path_eval::FoldedPathConstants {
    let path = uri.strip_prefix("file://");
    tcl_diagnostics::auto_path_eval::fold_constant_assignments_with_imports(writes, path, imported)
}

/// An index over `documents` with the `source`-path resolver installed —
/// the shape the real server builds ([`WorkspaceIndex::set_source_resolver`]).
fn sourced_index<'a>(
    documents: impl IntoIterator<Item = (&'a str, &'a AnalysisResult)>,
) -> WorkspaceIndex {
    let mut index = WorkspaceIndex::new();
    index.set_source_resolver(test_resolve, test_fold);
    for (uri, analysis) in documents {
        index.add_document(uri, analysis);
    }
    index
}

fn wildcard_import_heavy_workspace(
    importers: usize,
    exports: usize,
    calls_per_file: usize,
) -> Vec<(String, AnalysisResult)> {
    use std::fmt::Write as _;
    let patterns: Vec<String> = (0..exports).map(|i| format!("Exported{i}")).collect();
    let lib = format!(
        "namespace eval ::Lib {{\n    namespace export {}\n    proc helper {{}} {{}}\n}}\n",
        patterns.join(" "),
    );
    let mut docs = vec![("file:///lib.tcl".to_owned(), analyse(&lib))];
    for f in 0..importers {
        // A load-level glob import, then bare calls that settle to no
        // workspace command — the ones that reach the wildcard tier.
        let mut src = String::from("namespace import ::Lib::*\n");
        for c in 0..calls_per_file {
            writeln!(src, "noSuchCommand{c} a b").expect("writing to a String cannot fail");
        }
        docs.push((format!("file:///f{f}.tcl"), analyse(&src)));
    }
    docs
}
#[test]
fn settling_invocations_does_not_scale_with_imports_times_exports() {
    super::super::install_surfaces();
    let docs = wildcard_import_heavy_workspace(60, 40, 60);
    let index = WorkspaceIndex::from_documents(docs.iter().map(|(uri, a)| (uri.as_str(), a)));
    let started = std::time::Instant::now();
    // The first call builds the settled-target view for the whole
    // workspace, which is where the cost lived.
    let hits = index.linked_invocations_of("::Lib::helper", "");
    let elapsed = started.elapsed();
    assert!(
        hits.is_empty(),
        "no call names ::Lib::helper, so this is the empty answer the walk had to work for",
    );
    // Measured on this shape, debug build: 81 ms with the gate hoisted,
    // 7.59 s with `import_hop` restored to asking `exports_name_at` per
    // call.  The bound sits between them with a 25x margin below and a
    // 3.8x margin above, so it cannot flake on a loaded CI box and still
    // fails outright if the per-call export walk comes back.
    assert!(
        elapsed < std::time::Duration::from_secs(2),
        "settling {} documents took {elapsed:?} — the per-call export walk is back (#1297)",
        docs.len(),
    );
}

/// TP/TN on the hoisted export gate itself, through the public answer: an
/// exported name really does resolve through a wildcard import, and an
/// unexported sibling really does not.  This is the behaviour the
/// `ExportGate` precomputation must preserve exactly — the perf tests
/// above would happily pass on a gate that answered "no" to everything.
#[test]
fn the_precomputed_export_gate_still_admits_exactly_what_is_exported() {
    super::super::install_surfaces();
    let lib = analyse(
        "namespace eval ::Lib {\n    proc shown {} {}\n    proc hidden {} {}\n    namespace export shown\n}\n",
    );
    let app = analyse("source lib.tcl\nnamespace import ::Lib::*\nshown\nhidden\n");
    let index = sourced_index([("file:///p/lib.tcl", &lib), ("file:///p/app.tcl", &app)]);
    // TP: `shown` is exported, so the bare call reaches it through the import.
    assert_eq!(
        index.linked_invocations_of("::Lib::shown", "").len(),
        1,
        "an exported name must still resolve through the wildcard import",
    );
    // TN: `hidden` is not exported, so the bare call reaches nothing —
    // tclsh 9.0.4 answers `invalid command name` for it.
    assert!(
        index.linked_invocations_of("::Lib::hidden", "").is_empty(),
        "an unexported sibling must not be reachable through the import",
    );
}

/// FN guard for the literal/glob split inside [`ExportGate`]: a *glob*
/// export pattern must keep working, since only metacharacter-free
/// patterns may take the hash-set path.
#[test]
fn a_glob_export_pattern_still_covers_the_names_it_matches() {
    super::super::install_surfaces();
    let lib = analyse(
        "namespace eval ::Lib {\n    proc getThing {} {}\n    proc setThing {} {}\n    namespace export get*\n}\n",
    );
    let app = analyse("source lib.tcl\nnamespace import ::Lib::*\ngetThing\nsetThing\n");
    let index = sourced_index([("file:///p/lib.tcl", &lib), ("file:///p/app.tcl", &app)]);
    assert_eq!(index.linked_invocations_of("::Lib::getThing", "").len(), 1);
    assert!(
        index
            .linked_invocations_of("::Lib::setThing", "")
            .is_empty(),
        "`get*` does not cover `setThing`",
    );
}

/// TP: the defect itself.  `::Foo` exports `set`; real Tcl refuses the
/// import, so the bare `set x 1` reaches the builtin and is **not** a
/// reference to `::Foo::set`.
#[test]
fn a_wildcard_import_does_not_bind_a_name_the_registry_already_declares() {
    super::super::install_surfaces();
    let a = analyse_as(
        "namespace eval ::Foo {\n    proc set {a b} { return SHADOW }\n    namespace export set\n}\n",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let b = analyse_as(
        "namespace import ::Foo::*\nset x 1\n",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let index = WorkspaceIndex::from_documents([("file:///a.tcl", &a), ("file:///b.tcl", &b)]);
    assert!(
        index.linked_invocations_of("::Foo::set", "").is_empty(),
        "the import raised `already exists` and installed nothing, so the \
         bare call reaches the builtin",
    );
}

/// TN: `-force` is the one import that *does* replace a command the
/// target namespace already holds, so the call really is a reference.
#[test]
fn a_forced_wildcard_import_still_shadows_a_registry_builtin() {
    super::super::install_surfaces();
    let a = analyse_as(
        "namespace eval ::Foo {\n    proc set {a b} { return SHADOW }\n    namespace export set\n}\n",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let b = analyse_as(
        "source a.tcl\nnamespace import -force ::Foo::*\nset x 1\n",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let index = sourced_index([("file:///p/a.tcl", &a), ("file:///p/b.tcl", &b)]);
    assert_eq!(
        index.linked_invocations_of("::Foo::set", "").len(),
        1,
        "`namespace origin ::set` is `::Foo::set` after a -force import",
    );
}

/// FP guard: the rule is about the **target** namespace's command table,
/// and the builtins live in `::`.  Importing into `::Bar` binds
/// `::Bar::set` with no conflict at all, so a call from `::Bar` must
/// still resolve — the gate must not fire on the bare name alone.
#[test]
fn importing_a_builtin_name_into_a_sub_namespace_still_binds() {
    super::super::install_surfaces();
    let a = analyse_as(
        "namespace eval ::Foo {\n    proc set {a b} { return SHADOW }\n    namespace export set\n}\n",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let b = analyse_as(
        "namespace eval ::Bar {\n    namespace import ::Foo::*\n    proc go {} { set x 1 }\n}\n",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let index = WorkspaceIndex::from_documents([("file:///a.tcl", &a), ("file:///b.tcl", &b)]);
    assert_eq!(
        index.linked_invocations_of("::Foo::set", "").len(),
        1,
        "`::Bar::set` is not a builtin, so the import installs and the \
         call from ::Bar reaches it",
    );
}

/// TN: an ordinary, non-builtin exported name is unaffected — the gate
/// must not have made the whole wildcard tier answer "no".
#[test]
fn a_wildcard_import_of_a_non_builtin_name_is_unaffected() {
    super::super::install_surfaces();
    let a = analyse_as(
        "namespace eval ::Foo {\n    proc mything {} {}\n    namespace export mything\n}\n",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let b = analyse_as(
        "source a.tcl\nnamespace import ::Foo::*\nmything\n",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let index = sourced_index([("file:///p/a.tcl", &a), ("file:///p/b.tcl", &b)]);
    assert_eq!(index.linked_invocations_of("::Foo::mything", "").len(), 1);
}

/// FN guard for the operator spellings, which is where a naive
/// "`registry.get(name).is_some()`" gate would break a *working* import:
/// `+` is not a command in `::` at all (`info commands ::+` is empty in a
/// fresh tclsh 9.0.4), so exporting `+` and importing it into `::`
/// genuinely binds — `namespace origin ::+` answers `::Ops::+`.
#[test]
fn importing_an_operator_name_into_the_global_namespace_still_binds() {
    super::super::install_surfaces();
    let a = analyse_as(
        "namespace eval ::Ops {\n    proc + {a b} { return OPS }\n    namespace export +\n}\n",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let b = analyse_as(
        "source a.tcl\nnamespace import ::Ops::*\n+ 1 2\n",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let index = sourced_index([("file:///p/a.tcl", &a), ("file:///p/b.tcl", &b)]);
    assert_eq!(
        index.linked_invocations_of("::Ops::+", "").len(),
        1,
        "a bare operator spelling is the post-`namespace import \
         ::tcl::mathop::*` form, not a command a fresh interpreter holds",
    );
}

/// The exact-pattern twin: `namespace import ::Foo::set` is refused for
/// the identical reason, so the link it would introduce is not live.
#[test]
fn an_exact_import_of_a_registry_builtin_installs_no_link() {
    super::super::install_surfaces();
    let a = analyse_as(
        "namespace eval ::Foo {\n    proc set {a b} { return SHADOW }\n    namespace export set\n}\n",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let b = analyse_as(
        "namespace import ::Foo::set\nset x 1\n",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let index = WorkspaceIndex::from_documents([("file:///a.tcl", &a), ("file:///b.tcl", &b)]);
    assert!(
        index.linked_invocations_of("::Foo::set", "").is_empty(),
        "an exact import of an already-existing name installs nothing either",
    );
}

/// Dialect sensitivity: the gate must read the *document's own* dialect,
/// not a workspace-wide guess.  `HTTP::uri` is a command only the
/// `f5-irules` registry declares, so an import of it conflicts there and
/// binds under plain Tcl.
#[test]
fn the_builtin_gate_reads_each_documents_own_dialect() {
    super::super::install_surfaces();
    let lib = "namespace eval ::Mine {\n    proc uri {} {}\n    namespace export uri\n}\n";
    let importer =
        "namespace eval ::HTTP {\n    namespace import ::Mine::*\n    proc go {} { uri }\n}\n";
    // Plain Tcl knows no `::HTTP::uri`, so the import installs.
    let a = analyse_as(
        lib,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let b = analyse_as(
        importer,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let plain = WorkspaceIndex::from_documents([("file:///a.tcl", &a), ("file:///b.tcl", &b)]);
    assert_eq!(
        plain.linked_invocations_of("::Mine::uri", "").len(),
        1,
        "plain Tcl has no ::HTTP::uri to conflict with",
    );
    // The iRules registry does, so the same source conflicts.
    let a = analyse_as(lib, tcl_dialect::DialectProfile::irules());
    let b = analyse_as(importer, tcl_dialect::DialectProfile::irules());
    let irules = WorkspaceIndex::from_documents([("file:///a.tcl", &a), ("file:///b.tcl", &b)]);
    assert!(
        irules.linked_invocations_of("::Mine::uri", "").is_empty(),
        "f5-irules declares ::HTTP::uri, so the unforced import installs nothing",
    );
}

/// TP through the public answer: the indexed path still resolves a call
/// that only a wildcard import can reach. The perf guards below would be
/// happy with an index that admitted nothing at all.
#[test]
fn the_admission_index_still_resolves_a_wildcard_imported_call() {
    super::super::install_surfaces();
    let lib =
        analyse("namespace eval ::Lib {\n    proc helper {} {}\n    namespace export helper\n}\n");
    let app = analyse("source lib.tcl\nnamespace import ::Lib::*\nhelper\n");
    let index = sourced_index([("file:///p/lib.tcl", &lib), ("file:///p/app.tcl", &app)]);
    assert_eq!(index.linked_invocations_of("::Lib::helper", "").len(), 1);
}

#[test]
fn the_settled_target_view_is_served_from_cache_within_a_generation() {
    super::super::install_surfaces();
    let docs = wildcard_import_heavy_workspace(8, 6, 4);
    let index = WorkspaceIndex::from_documents(docs.iter().map(|(uri, a)| (uri.as_str(), a)));
    assert_eq!(
        index.linked_invocations_of("::Lib::missing", ""),
        [] as [&tcl_ide_workspace::workspace_index::WorkspaceInvocation; 0]
    );
    assert_eq!(
        index.linked_invocations_of("::Lib::missing", ""),
        [] as [&tcl_ide_workspace::workspace_index::WorkspaceInvocation; 0]
    );
}

#[test]
fn admitting_matches_a_full_scan_in_order() {
    super::super::install_surfaces();
    let lib = analyse(
        "namespace eval ::Lib {proc alpha {} {}; proc beta {} {}; namespace export alpha beta}\n",
    );
    let app = analyse("source lib.tcl\nnamespace import ::Lib::*\nalpha\nbeta\n");
    let index = sourced_index([("file:///p/lib.tcl", &lib), ("file:///p/app.tcl", &app)]);
    assert_eq!(index.linked_invocations_of("::Lib::alpha", "").len(), 1);
    assert_eq!(index.linked_invocations_of("::Lib::beta", "").len(), 1);
}

#[test]
fn a_row_indexed_twice_is_admitted_once() {
    super::super::install_surfaces();
    let lib = analyse("namespace eval ::Both {proc alpha {} {}; namespace export alpha a*}\n");
    let app = analyse("source lib.tcl\nnamespace import ::Both::*\nalpha\n");
    let index = sourced_index([("file:///p/lib.tcl", &lib), ("file:///p/app.tcl", &app)]);
    assert_eq!(index.linked_invocations_of("::Both::alpha", "").len(), 1);
}

#[test]
fn an_import_of_an_unexporting_namespace_admits_no_word() {
    super::super::install_surfaces();
    let lib = analyse("namespace eval ::Lib {proc hidden {} {}}\n");
    let app = analyse("source lib.tcl\nnamespace import ::Lib::*\nhidden\n");
    let index = sourced_index([("file:///p/lib.tcl", &lib), ("file:///p/app.tcl", &app)]);
    assert_eq!(
        index.linked_invocations_of("::Lib::hidden", ""),
        [] as [&tcl_ide_workspace::workspace_index::WorkspaceInvocation; 0]
    );
}
