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

//! Generate the Zed tree-sitter highlight queries (`highlights.scm`) command
//! classification from the Rust command registry — so the coarse, offline
//! first-paint highlight layer stops drifting from `tcl-registry`, picks up new
//! commands automatically on `make generate`, and covers every editor language
//! (not just Tcl).
//!
//! ## What is and isn't generated
//!
//! A tree-sitter grammar is a *separate parser* from our lexer, so we cannot
//! make it track our parse tree. What we can do is stop hand-maintaining the
//! `(#any-of? …)` command lists: the registry already knows every command, its
//! dialect availability, and how it is classified (`CONTROL_FLOW`,
//! `LANGUAGE_KEYWORD`, otherwise a builtin), so we project those buckets into
//! one query per language — excluding the `tclUnixTest.c` debug-build
//! commands and `tcl::`-internal-namespace noise
//! ([`util::is_internal_or_test_harness_noise`]) that are real registry
//! entries but not "common" by any definition (see
//! [`crate::gen_tmlanguage_keywords`], which shares this filter).
//!
//! The structural rules (comments, strings, numbers, variables, operators,
//! punctuation) and the grammar's *dedicated-node* keywords (`if`, `while`,
//! `foreach`, `proc`, `namespace`, `try`, …) stay as a static template: those
//! are matched by grammar node type, not by command name, so the registry has
//! nothing to say about them.
//!
//! ## Dialect awareness — and its hard limit
//!
//! Each editor language directory maps to a `SpecSurface`, and we emit a query
//! scoped to it (Tcl+Tk, iRules, iApps, Expect). But a tree-sitter query is
//! *static per file type*: it cannot know whether a given `.tcl` file targets
//! 8.4 or 9.0, and Zed cannot swap queries by a runtime dialect setting. So the
//! base layer uses an over-approximating **union** per language (e.g. all Tcl
//! versions + Tk); a command added in 9.0 will paint as a builtin even in an
//! 8.4 file. That is intentional: precise per-version correctness is the LSP
//! **semantic-token** layer's job (the server knows the configured dialect and
//! its tokens paint over this one). Over-inclusion here is a harmless cosmetic
//! over-approximation, never a wrong diagnostic.
//!
//! Run `cargo xtask gen-zed-queries` to (re)write the files; `--check` verifies
//! the committed files match, exiting non-zero on drift.

use std::collections::BTreeSet;
use std::fs;
use std::process::ExitCode;

use anyhow::{Context, Result};
use tcl_dialect::DialectProfile;
use tcl_dialect::model::{LENIENT_ENVIRONMENT_ID, SpecProvider, surface_provided_by};
use tcl_registry::CommandRegistry;
use tcl_registry::model::ResolvedContext;
use tcl_registry::traits::Traits;

use crate::editor_extensions::{ZED_LANGUAGES, ZedSource};
use crate::util::{self, repo_root, write_if_changed};

/// A language directory we emit a query for, and the dialect profile whose
/// static-grammar surface it covers.
struct Target {
    /// Directory under `editors/zed/languages/`.
    dir: &'static str,
    /// The canonical environment id this language renders — the one
    /// dialect-name ingress for the target, resolved through
    /// [`crate::environment`] for its profile, its registry generation, and
    /// the [`ResolvedContext`] its ambient-package filter is answered under.
    id: &'static str,
    /// The dialect profile this language renders. The first-paint layer
    /// takes the profile's `grammar_union` — the deliberately coarse
    /// over-approximation for static grammars (dialect-profile-model.md
    /// §10) — and its `base_layers` command packs.
    profile: &'static DialectProfile,
}

/// Command words the tree-sitter-tcl grammar parses as dedicated node types
/// rather than generic `(command …)` nodes. They are highlighted structurally
/// by the static template, so we must not also list them in the generated
/// `#any-of?` buckets.
const GRAMMAR_NODE_WORDS: &[&str] = &[
    "if",
    "else",
    "elseif",
    "while",
    "foreach",
    "for",
    "proc",
    "namespace",
    "try",
    "catch",
    "finally",
    "set",
    "expr",
    "switch",
];

/// `expr` operator spellings the vendored tree-sitter-tcl grammar (rev pinned
/// in `rust/zed-query-check/vendor/REV`) tokenises as dedicated anonymous
/// grammar symbols inside its `unpack`/operator production — confirmed by
/// grepping that grammar's generated `parser.c` symbol table. Only these may
/// appear in a `[ "…" ] @operator` literal-token list; a tree-sitter query
/// listing any other string there is a `QueryError` (`NodeType`), since the
/// grammar has no such anonymous token to match. Everything else `tcl-syntax`
/// knows about as an operator — the TIP 461 string-ordering four (`lt`/`le`/
/// `gt`/`ge`, added in Tcl 9.0, newer than this grammar rev) and every iRules
/// word operator (`contains`, `and`, …, which this generic Tcl grammar has no
/// knowledge of at all) — parses as a plain `simple_word` and must be matched
/// by content instead, the same way `@boolean`'s `"true"`/`"false"` already
/// are below.
const GRAMMAR_LITERAL_OPERATOR_TOKENS: &[&str] = &[
    "!", "!=", "%", "&", "&&", "*", "**", "+", "-", "/", "<", "<<", "<=", "==", ">", ">=", ">>",
    "^", "eq", "in", "ne", "ni", "|", "||", "~",
];

/// The profile's registry: `build_default` plus its on-demand command
/// packs, stamped with the profile so mask queries apply its profile-level
/// exclusion (§9 — the operator-head exclusion).
///
/// The environment's registry generation, through the one ingress seam —
/// the same store (and the same profile stamp, which `classify` reads back
/// for its ambient-package filter) the retired `registry_for_profile`
/// published, shared by handle.
fn registry_for(profile: &'static DialectProfile) -> &'static CommandRegistry {
    crate::environment::store_for_profile(profile)
}

/// The Tcl grammar name in a Zed language's `config.toml`.
const TCL_GRAMMAR: &str = "tcl";

/// The `grammar = "…"` value of a Zed language directory's `config.toml`.
fn zed_grammar(dir: &str) -> String {
    let path = repo_root().join(format!("editors/zed/languages/{dir}/config.toml"));
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
    text.lines()
        .find_map(|line| line.strip_prefix("grammar = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_else(|| panic!("{} names no grammar", path.display()))
        .to_owned()
}

/// The languages we generate queries for: every Zed language directory that
/// uses the Tcl grammar and whose registrations come from the plain Tcl
/// environment or from one environment of its own (iRules, iApps, Expect).
/// Those directories share the `tcl` grammar and would otherwise ship no query
/// of their own, so this gives them a first-paint highlight layer. A directory
/// on another grammar (BIG-IP configuration, APL) keeps a hand-written query
/// for it.
fn targets() -> Vec<Target> {
    ZED_LANGUAGES
        .iter()
        .filter_map(|zed| {
            let id = match zed.source {
                ZedSource::Union => LENIENT_ENVIRONMENT_ID,
                ZedSource::Environment(id) => id,
                ZedSource::Extra(_) => return None,
            };
            (zed_grammar(zed.dir) == TCL_GRAMMAR).then(|| Target {
                dir: zed.dir,
                id,
                profile: crate::environment::profile_for_dialect(id),
            })
        })
        .collect()
}

/// The three command buckets projected from the registry for one dialect set.
#[derive(Default)]
struct Buckets {
    control: BTreeSet<String>,
    keyword: BTreeSet<String>,
    builtin: BTreeSet<String>,
}

impl Buckets {
    fn total(&self) -> usize {
        self.control.len() + self.keyword.len() + self.builtin.len()
    }
}

/// Classify every command available in `dialects` into a highlight bucket.
///
/// Only the **ambient** command surface is projected — commands with a
/// `required_package` (all of Tk, tcllib, stdlib packages, itcl, ticklecharts)
/// are only available after a `package require`, which is per-file state the
/// static query cannot know. Those are deliberately left to the LSP semantic-
/// token layer, which sees the file's requires. iRules/iApps/Expect commands
/// carry no package (they are ambient in their runtimes), so they stay.
///
/// Namespaced ambient commands are kept: they are the *point* of the dialect
/// scoping (the F5 surface — `HTTP::uri`, `LB::server` — is entirely
/// namespaced), and the tcl grammar parses `ns::cmd` as one `simple_word`.
fn classify(
    reg: &CommandRegistry,
    context: &ResolvedContext,
    providers: &'static [SpecProvider],
) -> Buckets {
    let mut b = Buckets::default();

    for name in reg.command_names() {
        if name == util::DISABLED_SENTINEL || GRAMMAR_NODE_WORDS.contains(&name) {
            continue;
        }
        if !util::is_safe_command_name(name) || util::is_internal_or_test_harness_noise(name) {
            continue;
        }
        // A name may carry several specs (`link` and `oo::Helpers::link`
        // are each a 9.0 core entry *plus* an 8.6 Tcllib `ooutil` one), and
        // this projection spans the profile's whole grammar union rather
        // than one version — so the question is "is this word a keyword in
        // any dialect the grammar covers", which no single-spec lookup can
        // answer. `get`/`get_for_surface` return one spec (the last
        // registered / the tightest-gated), which for those two names is the
        // `ooutil` twin — and the package rule below then dropped an ambient
        // core keyword from the highlight set entirely.
        //
        // Library commands (Tk / tcllib / stdlib packages) load dynamically
        // via `package require`; the LSP handles those. Keep only ambient
        // commands — including packages the profile ships ambiently (§7.1:
        // the F5 surfaces are the profile's own runtime, not a require).
        // The ambient-package question is asked of the **threaded target's**
        // resolved context (`placement_is_ambient` — the documented twin of
        // the retired `DialectProfile::is_ambient_package`) rather than read
        // back off the generation's profile stamp, so this arm no longer
        // depends on the stamp surviving. The generator drift gates
        // (`--check`, and `committed_command_data_equals_live_registry`) are
        // the oracle: the emitted queries are byte-identical.
        let Some(spec) = reg.specs(name).iter().find(|spec| {
            reg.spec_visible_to(spec, providers)
                && spec
                    .required_package
                    .is_none_or(|pkg| context.placement_is_ambient(pkg))
        }) else {
            continue;
        };

        if spec.traits.contains(Traits::CONTROL_FLOW) {
            b.control.insert(name.to_owned());
        } else if spec.traits.contains(Traits::LANGUAGE_KEYWORD) {
            b.keyword.insert(name.to_owned());
        } else {
            b.builtin.insert(name.to_owned());
        }
    }
    b
}

/// Derive the generated lexical special-variable bucket from the shared
/// Registry catalogue, restricted to the language's provider union.
fn variable_spellings(reg: &CommandRegistry, providers: &[SpecProvider]) -> BTreeSet<String> {
    reg.special_vars()
        .filter(|spec| surface_provided_by(spec.surface, providers))
        .map(|spec| spec.name.to_owned())
        .collect()
}

/// Derive the generated `@operator` bucket from shared expression operators,
/// restricted to the supplied providers.
fn operator_spellings(providers: &'static [SpecProvider]) -> BTreeSet<String> {
    tcl_syntax::expr::operators::ALL_BIN_OPS
        .iter()
        .map(|op| op.spec())
        .chain(
            tcl_syntax::expr::operators::ALL_UNARY_OPS
                .iter()
                .map(|op| op.spec()),
        )
        .filter(|spec| {
            spec.surface
                .is_none_or(|rows| surface_provided_by(rows, providers))
        })
        .map(|spec| spec.spelling.to_owned())
        .collect()
}

/// Render a sorted set as `#any-of?` argument tokens, wrapped at 6 per line
/// with 4-space continuation indent.
fn render_any_of(names: &BTreeSet<String>) -> String {
    const PER_LINE: usize = 6;
    if names.is_empty() {
        // A `#any-of?` needs at least one argument; emit a sentinel that can
        // never match a real command word rather than an empty (invalid) list.
        return "    \"\\u0000never\"".to_owned();
    }
    names
        .iter()
        .map(|n| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .chunks(PER_LINE)
        .map(|chunk| format!("    {}", chunk.join(" ")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Build a full `highlights.scm` from the static template and the registry
/// buckets for one language's dialect set.
fn render(
    reg: &CommandRegistry,
    context: &ResolvedContext,
    providers: &'static [SpecProvider],
) -> String {
    let b = classify(reg, context, providers);
    let variables = variable_spellings(reg, providers);
    let (literal_ops, word_ops): (BTreeSet<String>, BTreeSet<String>) =
        operator_spellings(providers)
            .into_iter()
            .partition(|op| GRAMMAR_LITERAL_OPERATOR_TOKENS.contains(&op.as_str()));
    format!(
        r#"; Tcl-family highlights for Zed
;
; DO NOT EDIT — the command-classification `#any-of?` lists below are generated
; from `tcl-registry` (scoped to this language's dialect) by
; `cargo xtask gen-zed-queries`. Structural rules are a static template in that
; generator. Run `make generate` after registry changes.

; Comments
(comment) @comment

; Strings and escapes
(quoted_word) @string
(escaped_character) @string.escape

; Numbers
(number) @number

((simple_word) @number
  (#match? @number "^[+-]?[0-9]+$"))

((simple_word) @boolean
  (#any-of? @boolean "true" "false"))

; Variables
(variable_substitution) @variable

(set (id) @variable)

(argument
  name: (_) @variable.parameter)

; Tcl built-in variables from the shared special-variable catalogue
((simple_word) @variable.builtin
  (#any-of? @variable.builtin
{variables}))

; Procedure definitions
"proc" @keyword.function

(procedure
  name: (_) @function.definition)

; Control-flow keywords parsed as dedicated grammar nodes
["if" "else" "elseif"] @keyword.control
["while" "foreach"] @keyword.control
["catch" "try" "finally"] @keyword.control
["set" "namespace"] @keyword
"expr" @function.builtin

; --- generated from tcl-registry: control-flow commands ---
(command
  name: (simple_word) @keyword.control
  (#any-of? @keyword.control
{control}))

; --- generated from tcl-registry: language keywords ---
(command
  name: (simple_word) @keyword
  (#any-of? @keyword
{keyword}))

; --- generated from tcl-registry: built-in commands ---
(command
  name: (simple_word) @function.builtin
  (#any-of? @function.builtin
{builtin}))

; Highlight unset / variable arguments as variables
(command
  name: (simple_word) @_kw
  arguments: (word_list) @variable
  (#any-of? @_kw "unset" "variable"))

; Generic command calls
(command
  name: (simple_word) @function)

; Operators recognised as dedicated tokens by the vendored tree-sitter-tcl
; grammar
(unpack) @operator

[
{literal_ops}
] @operator

; Word-shaped operators (TIP 461 string-ordering, iRules words) the vendored
; grammar parses as a plain word rather than a dedicated token — matched by
; content, like `@boolean` below.
((simple_word) @operator
  (#any-of? @operator
{word_ops}))

; Punctuation
["{{" "}}" "[" "]" ";"] @punctuation.bracket
"#,
        control = render_any_of(&b.control),
        keyword = render_any_of(&b.keyword),
        variables = render_any_of(&variables),
        builtin = render_any_of(&b.builtin),
        literal_ops = render_any_of(&literal_ops),
        word_ops = render_any_of(&word_ops),
    )
}

/// The `(relative-path, content)` query file for each target language.
fn generated_files() -> Vec<(String, String)> {
    targets()
        .into_iter()
        .map(|t| {
            let reg = registry_for(t.profile);
            (
                format!("editors/zed/languages/{}/highlights.scm", t.dir),
                render(
                    reg,
                    crate::environment::context_for_dialect(t.id),
                    t.profile.grammar_union,
                ),
            )
        })
        .collect()
}

/// Write (or, with `check`, verify) the per-language query files and print a
/// coverage report to stderr.
pub fn run(check: bool) -> Result<ExitCode> {
    let root = repo_root();

    for t in targets() {
        let reg = registry_for(t.profile);
        let b = classify(
            reg,
            crate::environment::context_for_dialect(t.id),
            t.profile.grammar_union,
        );
        eprintln!(
            "  {:<7} {:>4} commands ({} control, {} keyword, {} builtin)",
            t.dir,
            b.total(),
            b.control.len(),
            b.keyword.len(),
            b.builtin.len(),
        );
    }

    let mut drift = Vec::new();
    for (rel, content) in generated_files() {
        let path = root.join(&rel);
        if check {
            let current =
                fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
            if current != content {
                drift.push(rel);
            }
        } else {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).ok();
            }
            if write_if_changed(&path, &content)? {
                eprintln!("wrote {rel}");
            }
        }
    }

    if check && !drift.is_empty() {
        eprintln!(
            "{} Zed query file(s) are stale — run `cargo xtask gen-zed-queries`:",
            drift.len()
        );
        for rel in &drift {
            eprintln!("  - {rel}");
        }
        return Ok(ExitCode::from(1));
    }
    if check {
        eprintln!("OK: all Zed query files are in sync with the registry.");
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {

    use super::*;
    use tcl_dialect::model::Family;

    #[test]
    fn tcl_bucket_dwarfs_the_old_hand_list_and_is_disjoint() {
        crate::install_surfaces();
        // build_default already carries the Tk surface, so the plain-Tcl
        // profile's registry classifies the TK_AND_TCL union directly.
        let reg = registry_for(crate::environment::profile_for_dialect("tcl"));
        let b = classify(
            reg,
            crate::environment::context_for_dialect("tcl"),
            &[SpecProvider::Core(Family::Tcl), SpecProvider::Package("Tk")],
        );
        assert!(
            b.builtin.len() > 100,
            "expected the registry builtin surface to dwarf the ~30-entry hand list, got {}",
            b.builtin.len()
        );
        assert!(b.control.is_disjoint(&b.keyword));
        assert!(b.control.is_disjoint(&b.builtin));
        assert!(b.keyword.is_disjoint(&b.builtin));
        // Grammar-node words are never emitted.
        for w in GRAMMAR_NODE_WORDS {
            assert!(!b.control.contains(*w) && !b.keyword.contains(*w) && !b.builtin.contains(*w));
        }
    }

    #[test]
    fn special_variable_highlights_follow_shared_dialect_catalogue() {
        crate::install_surfaces();
        let tcl_providers = [SpecProvider::Core(Family::Tcl), SpecProvider::Package("Tk")];
        let tcl = variable_spellings(
            registry_for(crate::environment::profile_for_dialect("tcl")),
            &tcl_providers,
        );
        assert!(tcl.contains("auto_index"));
        assert!(tcl.contains("tcl_libPath"));
        assert!(!tcl.contains("static"));
    }

    #[test]
    fn irules_surface_exceeds_plain_tcl() {
        crate::install_surfaces();
        // Loading the iRules dialect must add the F5 command surface on top of
        // core Tcl — the whole point of dialect scoping.
        let tcl_providers: &[SpecProvider] =
            &[SpecProvider::Core(Family::Tcl), SpecProvider::Package("Tk")];
        let irules_providers: &[SpecProvider] = &[
            SpecProvider::Core(Family::Tcl),
            SpecProvider::Core(Family::F5Irules),
        ];
        let tcl = classify(
            registry_for(crate::environment::profile_for_dialect("tcl")),
            crate::environment::context_for_dialect("tcl"),
            tcl_providers,
        )
        .total();
        let irules = classify(
            registry_for(crate::environment::profile_for_dialect("f5-irules")),
            crate::environment::context_for_dialect("f5-irules"),
            irules_providers,
        )
        .total();
        assert!(
            irules > tcl,
            "iRules ({irules}) should exceed plain Tcl ({tcl}) once F5 commands load"
        );
    }

    /// Operator buckets include string-ordering and unary operators, with
    /// iRules word operators restricted to the iRules provider.
    #[test]
    fn operator_spellings_are_dialect_scoped_and_complete() {
        let tcl_ops =
            operator_spellings(&[SpecProvider::Core(Family::Tcl), SpecProvider::Package("Tk")]);
        for op in ["lt", "le", "gt", "ge", "!", "~", "eq", "ne", "in", "ni"] {
            assert!(tcl_ops.contains(op), "tcl: missing {op:?}: {tcl_ops:?}");
        }
        // iRules word operators are dialect-*identity* gated (`Some(IRULES)`
        // per operators.rs), so they must not leak into the plain-Tcl bucket.
        for op in [
            "contains",
            "starts_with",
            "matches_regex",
            "and",
            "or",
            "not",
        ] {
            assert!(
                !tcl_ops.contains(op),
                "tcl: should not contain the iRules-only {op:?}: {tcl_ops:?}"
            );
        }

        let irules_ops = operator_spellings(&[
            SpecProvider::Core(Family::Tcl),
            SpecProvider::Core(Family::F5Irules),
        ]);
        for op in [
            "contains",
            "starts_with",
            "ends_with",
            "equals",
            "matches_glob",
            "matches_regex",
            "and",
            "or",
            "not",
        ] {
            assert!(
                irules_ops.contains(op),
                "irules: missing {op:?}: {irules_ops:?}"
            );
        }
        // Every base-grammar operator is still present for iRules too.
        for op in ["lt", "le", "gt", "ge", "eq", "ne", "in", "ni", "+", "**"] {
            assert!(
                irules_ops.contains(op),
                "irules: missing base op {op:?}: {irules_ops:?}"
            );
        }
    }

    #[test]
    fn committed_queries_match_generated() {
        crate::install_surfaces();
        let root = repo_root();
        for (rel, content) in generated_files() {
            let path = root.join(&rel);
            let current = fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
            assert_eq!(
                current, content,
                "{rel} is stale — run `cargo xtask gen-zed-queries`"
            );
        }
    }

    /// Extract the quoted command tokens inside the three generated `#any-of?`
    /// blocks of a committed `highlights.scm` — the actual data shipped to Zed,
    /// parsed independently of how the generator formats it.
    fn committed_generated_commands(src: &str) -> BTreeSet<String> {
        let start = src
            .find("--- generated from tcl-registry: control-flow")
            .expect("generated-block start marker present");
        let end = src
            .find("; Highlight unset")
            .expect("post-generated marker present");
        let mut out = BTreeSet::new();
        let mut rest = &src[start..end];
        while let Some(i) = rest.find('"') {
            rest = &rest[i + 1..];
            let Some(j) = rest.find('"') else { break };
            let tok = &rest[..j];
            // Capture names (`@function.builtin`) are unquoted, so only real
            // command tokens land here; skip the empty-bucket sentinel.
            if !tok.is_empty() && tok != "\\u0000never" {
                out.insert(tok.to_owned());
            }
            rest = &rest[j + 1..];
        }
        out
    }

    /// The strongest freshness guarantee: the command data actually present in
    /// each committed query file must equal what the *live registry* classifies
    /// for that language — parsed from the shipped file, so it holds regardless
    /// of how the generator renders. A registry change that isn't regenerated
    /// fails here even if someone hand-edited the file to look plausible.
    #[test]
    fn committed_command_data_equals_live_registry() {
        crate::install_surfaces();
        for Target { dir, id, profile } in targets() {
            let reg = registry_for(profile);
            let b = classify(
                reg,
                crate::environment::context_for_dialect(id),
                profile.grammar_union,
            );
            let mut expected = BTreeSet::new();
            expected.extend(b.control.iter().cloned());
            expected.extend(b.keyword.iter().cloned());
            expected.extend(b.builtin.iter().cloned());

            let src = fs::read_to_string(
                repo_root().join(format!("editors/zed/languages/{dir}/highlights.scm")),
            )
            .unwrap();
            let committed = committed_generated_commands(&src);

            assert_eq!(
                committed, expected,
                "{dir}: committed tree-sitter command data has drifted from the \
                 registry — run `make generate`"
            );
        }
    }

    /// Ground-truth sentinels — hand-verified facts independent of the
    /// generator's own classification logic, so a `classify`/filter regression
    /// that still round-trips through `--check` is caught.
    #[test]
    fn ground_truth_sentinels() {
        let read = |dir: &str| {
            fs::read_to_string(
                repo_root().join(format!("editors/zed/languages/{dir}/highlights.scm")),
            )
            .unwrap()
        };
        let tcl = read("tcl");
        let irules = read("irules");
        let has = |s: &str, c: &str| s.contains(&format!("\"{c}\""));

        // Ambient core builtins must be present in the Tcl query.
        for c in ["puts", "lappend", "lindex", "incr", "dict", "regsub"] {
            assert!(has(&tcl, c), "tcl query is missing ambient builtin `{c}`");
        }
        // Package-gated library commands (Tk needs `package require Tk`) must be
        // absent — the LSP semantic-token layer colours those, not tree-sitter.
        for c in ["button", "canvas"] {
            assert!(
                !has(&tcl, c),
                "tcl query wrongly includes package-gated `{c}`"
            );
        }
        // Dialect scoping: the ambient F5 surface appears only in iRules.
        assert!(
            has(&irules, "HTTP::uri"),
            "irules query is missing F5 `HTTP::uri`"
        );
        assert!(
            !has(&tcl, "HTTP::uri"),
            "tcl query wrongly includes iRules `HTTP::uri`"
        );
        // The shared internal/test-harness filter also applies to queries.
        for c in ["testalarm", "testchannel", "tcl::process"] {
            assert!(!has(&tcl, c), "tcl query wrongly includes noise `{c}`");
        }
    }
}
