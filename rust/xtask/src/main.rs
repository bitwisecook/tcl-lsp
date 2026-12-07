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

//! `cargo xtask` — the native task runner for the workspace's build and check
//! tasks.
//!
//! Run a task with `cargo xtask <command>` (the workspace `.cargo/config.toml`
//! aliases `xtask` to `run --package xtask --`).
//!
//! Subcommands:
//!
//! - `kcs-index-links` — validate markdown links + KCS/design index coverage
//!   under `docs/`.
//! - `version` — derive the project version from `git describe`.
//! - `audit-option-dialects` — probe `OptionSpec` dialect gates against real
//!   tclsh 8.4/8.5/8.6/9.0 (`--check` instead cross-checks the audit's probe
//!   table against the registry's declared options — the audit↔registry drift
//!   gate).
//! - `callback-inventory` — generate or verify the registry-backed executable
//!   and callback surface inventory.
//! - `diag-tables` — generate the `docs/generated/` code tables from the
//!   `DiagCode` catalogue (`--check` to verify instead of write).
//! - `f5-query-builtins-doc` — verify `docs/references/f5_query/builtins.md`
//!   documents exactly the builtins `tcl-bigip-query` registers.
//! - `bigip-data-schema` — verify the hand-maintained BIG-IP object-spec data
//!   is internally consistent.
//! - `file-sizes` — hold every hand-written Rust file to 2,000 lines; the
//!   ledger of files already over it only shrinks.
//! - `catalogue-callers` — hold every spelling of `DialectProfile::all()`,
//!   `KNOWN_DIALECTS` and `available_dialects(` to an allowlist (`--check` is
//!   accepted for symmetry; the gate only verifies).
//! - `gen-editor-catalogs` — generate editor event catalogs and shared scaffold
//!   naming policy (`--check` to verify instead of write).
//! - `gen-editor-configs` — generate the Zed `extension.toml` language table,
//!   the Helix, Emacs, Neovim and Sublime guides' configuration and dialect
//!   lists, and `INSTALL-editors.md`'s extension lists from the environment
//!   registry (`--check` to verify instead of write).
//! - `gen-environment-docs` — generate the README dialect tables,
//!   `docs/generated/environments.md`, the dialect-selection KCS note's lists,
//!   and `ai/prompts/manifest.json` from the environment registry (`--check`
//!   to verify instead of write).
//! - `number-drift` — flag hand-rolled Tcl radix-prefix recognition outside
//!   `tcl_syntax::number`, and verify expression boundaries use
//!   `tcl_dialect::scan_expr_number`.
//! - `owner-resolution` — verify that the shared semantic-owner contract
//!   resolves to live source files and drift gates.
//! - `value-transfers` — flag a command recognised by name on the value axis
//!   outside the registry, and generate or verify the value-transfer
//!   inventory (`docs/generated/value-transfers.md`).
//! - `registry-axes` — flag a registry word (command, subcommand, option,
//!   member keyword, clause keyword, special variable) compared outside the
//!   registry, and generate or verify the per-axis ledger
//!   (`docs/generated/registry-axes.md`).
//! - `segmentation-drift` — flag a hand-rolled Tcl command-terminator scan
//!   or a private `Sep`/`Eol` word-start state machine outside the command /
//!   word boundary owners, and verify the owner/scanner corpus differential
//!   is still wired.
//! - `smoke-targets` — validate or execute the exact Cargo fallback for the
//!   convention-named smoke tier.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod audit_option_dialects;
mod bigip_data_schema;
mod callback_coverage;
mod callback_inventory;
#[path = "smoke_targets.rs"]
mod cargo_smoke;
mod catalogue_callers;
mod diag_emission;
mod diag_tables;
mod diagnostic_presentation;
mod dialect_drift;
mod editor_extensions;
mod environment;
mod evaluation_contexts;
mod f5query_builtins_doc;
mod file_sizes;
mod fixture_ownership;
mod fp_sweep;
mod gen_ai;
mod gen_bigip_grammars;
mod gen_bigip_model;
mod gen_bigip_reference_edges;
mod gen_bundled_environments;
mod gen_bundled_manifests;
mod gen_editor_catalogs;
mod gen_editor_configs;
mod gen_editor_dialects;
mod gen_editor_settings;
mod gen_environment_docs;
mod gen_equivalence_packs;
mod gen_irule_event_categories;
mod gen_irule_test_data;
mod gen_jetbrains;
mod gen_tmlanguage_keywords;
mod gen_vscode_package;
mod gen_zed_queries;
mod generated_provenance;
mod import_profile_defaults;
mod kcs_index_links;
mod number_drift;
mod object_recipe_gate;
mod owner_resolution;
mod pack_goldens;
mod parser_ownership;
mod plan_rows;
mod registry_axes;
mod registry_oracle;
mod release_facts;
mod release_operators;
mod resolution_drift;
mod retired_api_gate;
mod runtime_stdlib;
mod segmentation_drift;
mod semantic_ownership;
mod semantics_matrix;
mod sslictcl_data;
mod tcltest_sweep;
mod test_cleanup;
mod util;
mod value_transfers;
mod version;
mod workflow_sync;

/// Native build/check tasks for the tcl-lsp workspace.
#[derive(Parser)]
#[command(name = "xtask", about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run several subcommands in this one process, each given as one quoted
    /// argument (`'diag-tables --check'`). Every gate runs; the batch fails if
    /// any did. One process means one build check and one warm set of
    /// registry caches instead of one `cargo xtask` start-up per gate.
    Batch {
        /// The subcommands, each a space-separated argv after `xtask`.
        #[arg(required = true)]
        gates: Vec<String>,
    },

    #[command(flatten)]
    SemanticOwnership(semantic_ownership::Command),

    /// Validate markdown links + KCS/design index coverage under `docs/`.
    KcsIndexLinks,

    /// Validate or execute the exact Cargo fallback for the smoke tier.
    SmokeTargets {
        /// Operation to perform: check, run, or list.
        #[arg(default_value = "check")]
        operation: String,
        /// Restrict run/list execution to one Cargo package.
        #[arg(long)]
        package: Option<String>,
    },

    /// Print the project version (`git describe` → setuptools-scm scheme).
    Version,

    /// Probe `OptionSpec` dialect gates against real tclsh 8.4/8.5/8.6/9.0.
    AuditOptionDialects {
        /// Run the audit↔registry drift guard instead of probing tclsh: every
        /// audited option must be declared by the registry's `OptionSpec`
        /// tables. Exits non-zero on a disagreement.
        #[arg(long)]
        check: bool,
    },

    /// Regenerate source- and oracle-backed Tcl release tables.
    ReleaseFacts {
        /// Verify generated Rust against the committed extracted fact dataset.
        #[arg(long)]
        check: bool,
        /// Also check or refresh the dataset from pinned sources and interpreters.
        #[arg(long)]
        verify_sources: bool,
    },

    /// Verify or refresh the exact inventory of unknown evaluation-context declarations.
    EvaluationContexts {
        /// Fail when the committed unknown-context ratchet changes.
        #[arg(long)]
        check: bool,
    },

    /// Generate the registry-backed executable/callback surface inventory.
    CallbackInventory {
        /// Verify the committed JSON and Markdown reports instead of writing.
        #[arg(long)]
        check: bool,
    },

    /// Verify `docs/references/f5_query/builtins.md` documents exactly the
    /// builtins `tcl-bigip-query` registers — no more, no fewer.
    #[command(name = "f5-query-builtins-doc")]
    F5QueryBuiltinsDoc {
        /// Accepted for symmetry with the other gates (the lint always
        /// verifies; there is no generated form to write — see the module
        /// doc comment for why).
        #[arg(long)]
        check: bool,
    },

    /// Verify the hand-maintained BIG-IP object-spec data
    /// (`rust/tcl-bigip-schema/src/bigip/data/`) is internally consistent.
    #[command(name = "bigip-data-schema")]
    BigipDataSchema {
        /// Accepted for symmetry with the other gates (the lint always
        /// verifies; there is no generated form to write — see the module
        /// doc comment for why).
        #[arg(long)]
        check: bool,
    },

    /// Generate the `docs/generated/` code tables from the `DiagCode` catalogue.
    DiagTables {
        /// Verify the committed tables are in sync instead of rewriting them;
        /// exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Verify every non-internal, non-reserved `DiagCode` has at least one
    /// real construction site under `rust/tcl-unit/src`.
    #[command(name = "diag-emission-check")]
    DiagEmissionCheck,

    /// Generate the VS Code iRules-event catalog JSON from the command registry.
    GenEditorCatalogs {
        /// Verify the committed catalogs are in sync instead of rewriting them;
        /// exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Generate the editors' registered file-extension / language lists from
    /// the `DialectProfile` catalogue plus the bundled packs' `file_extension`
    /// rows.
    GenEditorExtensions {
        /// Verify the committed manifests are in sync instead of rewriting
        /// them; exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Project the bundled packs' `environment` blocks into the compiled
    /// environment seed (`rust/tcl-dialect/src/model/bundled_environments.rs`).
    GenBundledEnvironments {
        /// Verify the committed seed is in sync with the packs instead of
        /// rewriting it; exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Precompile which bundled packs may load manifest-only, and the
    /// packages that make each wanted (`rust/tcl-spectcl/src/bundled_manifest.rs`).
    GenBundledManifests {
        /// Verify the committed table matches `specs/` instead of rewriting
        /// it; exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Render the native Tcl 8.6 and iRules surfaces as `SpecTcl` packs under
    /// `rust/tcl-spectcl/equivalence/`, for like-for-like benchmarks.
    GenEquivalencePacks {
        /// Verify the committed packs match the native surfaces instead of
        /// rewriting them; exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Render the auth, GTM, net, PEM and sys model structs from the BIG-IP schema.
    GenBigipModel {
        /// Compare the generated modules without rewriting them.
        #[arg(long)]
        check: bool,
    },

    /// Render monitor inheritance reference edges from the BIG-IP schema.
    GenBigipReferenceEdges {
        /// Compare the generated edges without rewriting them.
        #[arg(long)]
        check: bool,
    },

    /// Render historical iRules categories for the compatibility API.
    GenIruleEventCategories {
        /// Compare the generated compatibility table without rewriting it.
        #[arg(long)]
        check: bool,
    },

    /// Import a private SCF capture as one versioned profile-default snapshot.
    ImportProfileDefaults {
        /// Path to the private `profile_base.conf` capture.
        input: PathBuf,
        /// Exact BIG-IP major.minor.maintenance.point version.
        #[arg(long)]
        version: String,
        /// Destination for the standalone snapshot.
        #[arg(long)]
        output: PathBuf,
        /// Compare the supplied output without rewriting it.
        #[arg(long)]
        check: bool,
    },

    /// Verify generated headers have a registered generator check.
    GeneratedProvenance {
        /// Reject historical outputs whose exact generator is still pending.
        #[arg(long)]
        strict: bool,
    },

    /// Generate the configuration the editor guides and manifests without a
    /// generator of their own carry (Zed `extension.toml`, Helix, Emacs,
    /// Neovim and Sublime guides, `INSTALL-editors.md`) from the compiled
    /// environment registry.
    GenEditorConfigs {
        /// Verify the committed regions are in sync instead of rewriting them;
        /// exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Generate the README dialect tables, `docs/generated/environments.md`,
    /// the dialect-selection KCS note's lists, and the AI prompt manifest from
    /// the compiled environment registry.
    GenEnvironmentDocs {
        /// Verify the committed documentation and manifest are in sync instead
        /// of rewriting them; exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Generate selectable editor dialect lists from `DialectProfile::all`.
    GenEditorDialects {
        /// Verify the committed projections are in sync instead of rewriting them.
        #[arg(long)]
        check: bool,
    },

    /// Generate the registry-backed iRule-test Tcl event and mock-stub data.
    GenIruleTestData {
        /// Verify the committed Tcl assets are in sync instead of rewriting
        /// them; exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Generate the Zed tree-sitter highlight query command lists from the
    /// command registry (`editors/zed/languages/tcl/highlights.scm`).
    GenZedQueries {
        /// Verify the committed query is in sync instead of rewriting it;
        /// exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Generate the Zed and VS Code BIG-IP configuration / APL grammars'
    /// vocabularies from their `tcl-bigip` owners.
    GenBigipGrammars {
        /// Verify the committed grammars are in sync instead of rewriting
        /// them; exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Generate the VS Code / `JetBrains` `TextMate` grammars' command-name
    /// keyword lists from the command registry.
    GenTmlanguageKeywords {
        /// Verify the committed grammars are in sync instead of rewriting
        /// them; exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Generate the VS Code diagnostic catalogue (`diagnosticCatalog.ts`).
    GenEditorSettings {
        /// Verify the committed catalogue is in sync instead of rewriting it;
        /// exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Regenerate the `tclLsp.*` sections of the VS Code `package.json`.
    GenVscodePackage {
        /// Verify instead of rewriting; exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Generate the `JetBrains` `DiagnosticCatalog.kt` from the `DiagCode` catalogue.
    GenJetbrainsCatalog {
        /// Verify instead of rewriting; exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Generate `ai/shared/diagnostics.json` from the `DiagCode` catalogue.
    GenAiDiagnostics {
        /// Verify instead of rewriting; exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Verify the installed `.github/workflows/` copies still match their
    /// canonical sources under `rust/bigip-report-gen/python/deploy/`.
    WorkflowSync {
        /// Verify instead of reinstalling; exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Flag a default-grammar re-lex, a grammar re-resolved from a dialect
    /// name, or a bare list split of document text: a document's grammar is
    /// resolved once at the ingress and threaded (dialect-drift gate).
    #[command(name = "dialect-drift")]
    DialectDrift {
        /// Accepted for symmetry with the other gates (the lint always
        /// verifies; it never rewrites).
        #[arg(long)]
        check: bool,
    },
    /// Flag hand-rolled Tcl radix-prefix recognition outside the value parser,
    /// and verify the single expression-number boundary scanner.
    #[command(name = "number-drift")]
    NumberDrift {
        /// Accepted for symmetry with the other gates (the lint always
        /// verifies; it never rewrites).
        #[arg(long)]
        check: bool,
    },

    /// Flag namespace-blind `.name ==` scans over `all_procs`/`all_classes`
    /// outside the shared resolution contract (the M1 drift class).
    #[command(name = "resolution-drift")]
    ResolutionDrift {
        /// Accepted for symmetry with the other gates (the lint always
        /// verifies; it never rewrites).
        #[arg(long)]
        check: bool,
    },

    /// Verify migrated parser routes and inventory further review sites.
    #[command(name = "parser-ownership")]
    ParserOwnership {
        /// Emit candidate Rust call sites and cross-language lexical leads.
        #[arg(long)]
        report: bool,
    },
    /// Flag a private Tcl command-terminator scan or a private word-start
    /// state machine outside the boundary owners, and verify the
    /// owner/scanner corpus differential is wired (segmentation-drift gate).
    #[command(name = "segmentation-drift")]
    SegmentationDrift {
        /// Accepted for symmetry with the other gates (the lint always
        /// verifies; it never rewrites).
        #[arg(long)]
        check: bool,
    },

    /// Flag consumers that parse a diagnostic message, fix description or
    /// replacement text instead of reading the typed payload (#2426).
    #[command(name = "diagnostic-presentation")]
    DiagnosticPresentation {
        /// Accepted for symmetry with the other gates (the lint always
        /// verifies; it never rewrites).
        #[arg(long)]
        check: bool,
    },

    /// Flag any code use of the retired dialect/registry APIs
    /// (`DialectProfile::by_name` and kin, the string-keyed registry
    /// doors, external `ProfileQueries`) — the zero-reference gate for
    /// centralised resolution.
    #[command(name = "retired-api-gate")]
    RetiredApiGate {
        /// Accepted for symmetry with the other gates (the lint always
        /// verifies; it never rewrites).
        #[arg(long)]
        check: bool,
    },

    /// Hold every `tcl-vm` list and dictionary recipe to the object
    /// materialization selector, outside a reviewed physical-only list.
    #[command(name = "object-recipe-gate")]
    ObjectRecipeGate {
        /// Accepted for symmetry with the other gates (the lint always
        /// verifies; it never rewrites).
        #[arg(long)]
        check: bool,
    },

    /// Hold every hand-written Rust file to 2,000 lines. The files already
    /// over it are listed in `docs/generated/rust-file-sizes.md`; the list
    /// only shrinks. Without `--check`, drops listed files that now fit.
    #[command(name = "file-sizes")]
    FileSizes {
        /// Verify only: fail when the ledger lists a file that now fits.
        #[arg(long)]
        check: bool,
    },

    /// Hold every caller of `DialectProfile::all()`, `KNOWN_DIALECTS` and
    /// `available_dialects(` to the allowlist in `rust/xtask/src/catalogue_callers.rs`: a list of names
    /// shown to a user reads the environment registry, not the catalogue.
    #[command(name = "catalogue-callers")]
    CatalogueCallers {
        /// Accepted for symmetry with the other gates (the gate always
        /// verifies; it never rewrites).
        #[arg(long)]
        check: bool,
    },

    /// Verify that the shared semantic-owner contract resolves to live source
    /// files, public entry points, and registered Makefile drift gates.
    #[command(name = "owner-resolution")]
    OwnerResolution,

    /// Survey tests that may assert private state; its reviewed ledger only shrinks.
    TestCleanup {
        /// Write the initial ledger, or remove entries and lower counts.
        #[arg(long, conflicts_with = "check")]
        write: bool,
        /// Verify the ledger matches without increasing its allowance.
        #[arg(long)]
        check: bool,
    },

    /// Check test fixture TSV readers and canonical oracle release keys.
    FixtureOwnership,

    /// Compare the registry and analyser with pinned Tcl, Tk, Jim and Tcllib.
    DefinitionsGate,

    /// Check that the plan's migration items name existing conformance rows
    /// (item 205): the umbrella items and every migration item in progress,
    /// the named items, or with `--all` every open migration item.
    PlanRows {
        /// Plan item numbers to check.
        items: Vec<u32>,
        /// Report every open migration item.
        #[arg(long)]
        all: bool,
    },

    /// Run every probe fixture as a conformance row across C Tcl 8.4–9.1,
    /// jimsh, the VM, the runtime, the analyser, the folder and the editor
    /// features, and check the committed probe outputs against the rows.
    Conformance {
        /// Rewrite the committed probe outputs from the rows.
        #[arg(long)]
        update: bool,
        /// Arguments for the test harness (a row filter, `--list`, …).
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        harness: Vec<String>,
    },

    /// Flag a command recognised by name on the value axis, and generate or
    /// verify the registry's value-transfer inventory
    /// (`docs/generated/value-transfers.md`).
    #[command(name = "value-transfers")]
    ValueTransfers {
        /// Verify the committed inventory instead of rewriting it; exit
        /// non-zero on drift, an unwaived site, or an unclassified gap.
        #[arg(long)]
        check: bool,
    },

    /// Generate or verify the coverage matrix of the four purity domains
    /// (`docs/generated/semantics-coverage.md`).
    #[command(name = "semantics-matrix")]
    SemanticsMatrix {
        /// Verify the committed matrix instead of rewriting it.
        #[arg(long)]
        check: bool,
    },

    /// Flag a word the registry declares — a command, subcommand, option
    /// spelling, member keyword, clause keyword, or special variable —
    /// compared outside `tcl-registry`, and generate or verify the per-axis
    /// ledger (`docs/generated/registry-axes.md`).
    #[command(name = "registry-axes")]
    RegistryAxes {
        /// Verify the committed ledger instead of rewriting it; exit non-zero
        /// on drift, a rising count, a stale pin, or a malformed waiver.
        #[arg(long)]
        check: bool,
    },

    /// Regenerate — or, with `--check`, verify — the golden snapshots of
    /// every shipped `.tclspec`. The gate that a loader change cannot
    /// silently alter what a shipped pack means.
    #[command(name = "pack-goldens")]
    PackGoldens {
        /// Verify instead of rewriting: fail listing every pack whose
        /// snapshot moved.
        #[arg(long)]
        check: bool,
    },

    /// Update or verify the embedded `SslicTcl` source-data bundle.
    SslictclData {
        /// Operation to perform: update (network-capable) or check (offline).
        operation: String,
        /// Fail when the newest source retrieval is older than this many days.
        #[arg(long)]
        max_age_days: Option<u64>,
    },

    /// Verify the embedded Tcl standard-library provenance and byte inventory.
    #[command(name = "runtime-stdlib")]
    RuntimeStdlib,

    /// Compare the iRules registry with a local BIG-IP schema/man-page
    /// extract; exact source omissions fail, newer registry entries are
    /// reported separately.
    #[command(name = "registry-oracle")]
    RegistryOracle {
        /// BIG-IP extract root containing `irule-schema-split/` and `man-*`.
        #[arg(long)]
        irules_root: PathBuf,
        /// Write or verify a deterministic Markdown report.
        #[arg(long)]
        output: Option<PathBuf>,
        /// Verify an existing report instead of writing it.
        #[arg(long)]
        check: bool,
    },

    /// Run the C tcltest suite through the VM + reference tclsh and regenerate the
    /// VM-vs-C parity scoreboard (`docs/design/runtime/rust-vm-tier-parity.md`).
    TcltestSweep {
        /// Which backend(s) to run: `vm` | `tclsh` | `both`.
        #[arg(long, default_value = "both")]
        backend: String,
        /// Sweep only these stems and print their results (repeatable; focused
        /// runs do not rewrite the committed scoreboard).
        #[arg(long = "stem")]
        stems: Vec<String>,
        /// Restrict each selected stem to Tcltest IDs matching this Tcl glob.
        /// Requires at least one `--stem`.
        #[arg(long)]
        r#match: Option<String>,
        /// Tcl source root containing `generic/`, `library/`, and `tests/`.
        /// Defaults to the release-specific environment override, the pinned
        /// repository tree, or a matching checkout under `$HOME/src`.
        #[arg(long)]
        tcl_root: Option<PathBuf>,
        /// Per-file timeout in seconds (default 120).
        #[arg(long)]
        timeout: Option<u64>,
        /// Verify the committed scoreboard is in sync instead of rewriting it;
        /// exit non-zero on drift.
        #[arg(long)]
        check: bool,
    },

    /// Dump every firing of one or more diagnostic/optimisation codes across
    /// a corpus, dialect-aware, grouped by message shape — the false-positive
    /// audit harness (`docs/design/compiler/fp-sweep.md`).
    FpSweep {
        /// Diagnostic/optimisation code to sweep (repeatable, e.g. `--code
        /// W111 --code W112`).
        #[arg(long = "code", required = true)]
        codes: Vec<String>,
        /// Corpus directory or file to sweep (repeatable). A directory is
        /// walked recursively for Tcl/iRules source files, direct `.txt`
        /// iRules, and iRules code blocks embedded in `.rst` documents.
        #[arg(long = "corpus", required = true)]
        corpus: Vec<PathBuf>,
        /// Sample locations printed per message shape.
        #[arg(long, default_value_t = 3)]
        examples: usize,
    },
}

fn main() -> anyhow::Result<ExitCode> {
    tcl_catalogue::install_with!(&tcl_spectcl::core_surfaces::JIM)
        .expect("the shipped list with Jim's surface installs");
    dispatch(Cli::parse().command)
}

fn batch(gates: &[String]) -> ExitCode {
    let mut failed = Vec::new();
    let started = std::time::Instant::now();
    for gate in gates {
        let argv = std::iter::once("xtask").chain(gate.split_whitespace());
        let gate_started = std::time::Instant::now();
        println!("==> xtask {gate}");
        let outcome = match Cli::try_parse_from(argv) {
            Ok(Cli {
                command:
                    Command::Batch { .. }
                    | Command::SemanticOwnership(semantic_ownership::Command::Check),
            }) => Err(anyhow::anyhow!(
                "a batch cannot contain an aggregate command"
            )),
            Ok(cli) => dispatch(cli.command),
            Err(err) => Err(err.into()),
        };
        let ok = match outcome {
            Ok(code) => code == ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: {err:#}");
                false
            }
        };
        println!(
            "<== xtask {gate}: {} in {:.1}s",
            if ok { "ok" } else { "FAILED" },
            gate_started.elapsed().as_secs_f64()
        );
        if !ok {
            failed.push(gate.as_str());
        }
    }
    println!(
        "xtask batch: {} of {} gates passed in {:.1}s",
        gates.len() - failed.len(),
        gates.len(),
        started.elapsed().as_secs_f64()
    );
    if failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        eprintln!("xtask batch: failed: {}", failed.join(", "));
        ExitCode::FAILURE
    }
}

fn dispatch(command: Command) -> anyhow::Result<ExitCode> {
    match command {
        Command::Batch { gates } => Ok(batch(&gates)),
        Command::SemanticOwnership(command) => command.run(),
        Command::KcsIndexLinks => kcs_index_links::run(),
        Command::SmokeTargets { operation, package } => {
            cargo_smoke::run(&operation, package.as_deref())
        }
        Command::Version => Ok(version::run()),
        Command::AuditOptionDialects { check } => audit_option_dialects::run(check),
        Command::ReleaseFacts {
            check,
            verify_sources,
        } => {
            release_operators::run(check, verify_sources)?;
            release_facts::run(check, verify_sources)
        }
        Command::CallbackInventory { check } => callback_inventory::run(check),
        Command::EvaluationContexts { check } => evaluation_contexts::run(check),
        Command::F5QueryBuiltinsDoc { check } => f5query_builtins_doc::run(check),
        Command::BigipDataSchema { check } => bigip_data_schema::run(check),
        Command::DiagTables { check } => diag_tables::run(check),
        Command::DiagEmissionCheck => Ok(diag_emission::run()),
        Command::GenEditorCatalogs { check } => gen_editor_catalogs::run(check),
        Command::GenEditorExtensions { check } => editor_extensions::run(check),
        Command::GenBundledEnvironments { check } => gen_bundled_environments::run(check),
        Command::GenBundledManifests { check } => gen_bundled_manifests::run(check),
        Command::GenEquivalencePacks { check } => gen_equivalence_packs::run(check),
        Command::GenBigipModel { check } => gen_bigip_model::run(check),
        Command::GenBigipReferenceEdges { check } => gen_bigip_reference_edges::run(check),
        Command::GenIruleEventCategories { check } => gen_irule_event_categories::run(check),
        Command::ImportProfileDefaults {
            input,
            version,
            output,
            check,
        } => import_profile_defaults::run(&input, &version, &output, check),
        Command::GeneratedProvenance { strict } => generated_provenance::run(strict),
        Command::GenEditorConfigs { check } => gen_editor_configs::run(check),
        Command::GenEditorDialects { check } => gen_editor_dialects::run(check),
        Command::GenEnvironmentDocs { check } => gen_environment_docs::run(check),
        Command::GenIruleTestData { check } => gen_irule_test_data::run(check),
        Command::GenZedQueries { check } => gen_zed_queries::run(check),
        Command::GenBigipGrammars { check } => gen_bigip_grammars::run(check),
        Command::GenTmlanguageKeywords { check } => gen_tmlanguage_keywords::run(check),
        Command::GenEditorSettings { check } => gen_editor_settings::run(check),
        Command::GenVscodePackage { check } => gen_vscode_package::run(check),
        Command::GenJetbrainsCatalog { check } => gen_jetbrains::run(check),
        Command::GenAiDiagnostics { check } => gen_ai::run(check),
        Command::WorkflowSync { check } => workflow_sync::run(check),
        Command::DialectDrift { check } => Ok(dialect_drift::run(check)),
        Command::ParserOwnership { report } => parser_ownership::run(report),
        Command::NumberDrift { check } => Ok(number_drift::run(check)),
        Command::ResolutionDrift { check } => Ok(resolution_drift::run(check)),
        Command::SegmentationDrift { check } => Ok(segmentation_drift::run(check)),
        Command::RetiredApiGate { check } => Ok(retired_api_gate::run(check)),
        Command::DiagnosticPresentation { check } => Ok(diagnostic_presentation::run(check)),
        Command::ObjectRecipeGate { check } => Ok(object_recipe_gate::run(check)),
        Command::RuntimeStdlib => runtime_stdlib::run(),
        Command::CatalogueCallers { check } => Ok(catalogue_callers::run(check)),
        Command::FileSizes { check } => file_sizes::run(check),
        Command::OwnerResolution => owner_resolution::run(),
        Command::FixtureOwnership => fixture_ownership::run(),
        Command::TestCleanup { write, check } => test_cleanup::run(write, check),
        Command::DefinitionsGate => definitions_gate(),
        Command::PlanRows { items, all } => plan_rows::run(&items, all),
        Command::Conformance { update, harness } => conformance(update, &harness),
        Command::ValueTransfers { check } => value_transfers::run(check),
        Command::RegistryAxes { check } => registry_axes::run(check),
        Command::SemanticsMatrix { check } => semantics_matrix::run(check),
        Command::PackGoldens { check } => Ok(pack_goldens::run(check)),
        Command::SslictclData {
            operation,
            max_age_days,
        } => sslictcl_data::run(&operation, max_age_days),
        Command::RegistryOracle {
            irules_root,
            output,
            check,
        } => registry_oracle::run(&irules_root, output.as_deref(), check),
        Command::TcltestSweep {
            backend,
            stems,
            r#match,
            tcl_root,
            timeout,
            check,
        } => tcltest_sweep::run(
            backend.parse()?,
            &stems,
            r#match.as_deref(),
            tcl_root.as_deref(),
            timeout,
            check,
        ),
        Command::FpSweep {
            codes,
            corpus,
            examples,
        } => fp_sweep::run(&codes, &corpus, examples),
    }
}

fn conformance(update: bool, harness: &[String]) -> anyhow::Result<ExitCode> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| root.join("target"), std::path::PathBuf::from);
    let cargo = env!("CARGO");
    let built = |command: &mut std::process::Command| -> anyhow::Result<()> {
        anyhow::ensure!(command.status()?.success(), "build failed: {command:?}");
        Ok(())
    };
    built(std::process::Command::new(cargo).current_dir(&root).args([
        "build",
        "--locked",
        "-p",
        "tcl-vm-cli",
        "--bin",
        "tclvm",
    ]))?;
    let runtime_target = target.join("conformance-runtime");
    let tommath = std::env::var_os("TCL_TOMMATH_DIR").map_or_else(
        || {
            root.join(format!(
                "tmp/tcl{}/libtommath",
                tcl_dialect::TclVersion::V9_0.patchlevel()
            ))
        },
        std::path::PathBuf::from,
    );
    built(
        std::process::Command::new(cargo)
            .current_dir(&root)
            .env("TCL_TOMMATH_DIR", tommath)
            .args([
                "build",
                "--locked",
                "--manifest-path",
                "runtime/rust/Cargo.toml",
            ])
            .arg("--target-dir")
            .arg(&runtime_target)
            .args(["--example", "run_script"]),
    )?;
    let mut test = std::process::Command::new(cargo);
    test.current_dir(&root)
        .args([
            "test",
            "--locked",
            "-p",
            "tcl-lsp-it",
            "--test",
            "conformance",
            "--",
        ])
        .args(harness)
        .env("TCL_LSP_TCLVM", target.join("debug/tclvm"))
        .env(
            "TCL_LSP_RUN_SCRIPT",
            runtime_target.join("debug/examples/run_script"),
        )
        .env("TCL_LSP_REQUIRE_TCLSH", "1");
    if update {
        test.env("TCL_LSP_CONFORMANCE_UPDATE", "1");
    }
    Ok(if test.status()?.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn definitions_gate() -> anyhow::Result<ExitCode> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let directory = std::env::var_os("TCL_LSP_DEFINITIONS_WORK").map_or_else(
        || root.join("tmp/command-definitions"),
        std::path::PathBuf::from,
    );
    std::fs::create_dir_all(&directory)?;
    let directory = directory.canonicalize()?;
    let status = std::process::Command::new(env!("CARGO"))
        .current_dir(root)
        .args([
            "test",
            "--locked",
            "-p",
            "tcl-compiler-it",
            "--test",
            "command_definitions",
            "--",
            "--nocapture",
        ])
        .env("TCL_LSP_DEFINITIONS_WORK", directory)
        .status()?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Install the shipped surfaces and Jim's, as the binary does, before a test's first registry read.
#[cfg(test)]
pub(crate) fn install_surfaces() {
    tcl_catalogue::install_with!(&tcl_spectcl::core_surfaces::JIM)
        .expect("the surface set installs");
}
