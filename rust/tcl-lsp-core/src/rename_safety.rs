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

//! Rename **safety gate** — the one place that decides a rename must be
//! *refused* rather than answered with an edit set.
//!
//! # The oracle question
//!
//! A rename is a textual edit, and the only question that matters is what
//! the program does *after* it: a rename is safe exactly when the program's
//! runtime binding structure is preserved.  When static analysis cannot
//! prove that, the answer must be a refusal with a precise reason, never a
//! partial edit set — a refused rename costs the user a keystroke, a wrong
//! one silently breaks running code.
//!
//! tclsh 9.0.4 and 8.6.16 agree byte-for-byte on every shape gated here;
//! the transcripts are pinned as tests in this module and in
//! `rust/tcl-lsp-server/tests/e2e/rename_safety.rs`.
//!
//! # What is gated
//!
//! ## Untracked receivers
//!
//! ```tcl
//! oo::class create Vector3d {
//!     constructor {args} {
//!         set other [lindex $args 0]
//!         if {[info object isa typeof $other ::Vector3d]} { set _x [$other X] }
//!     }
//!     method X {} { return $_x }
//!     export X
//! }
//! ```
//!
//! `$other` holds a live `Vector3d` at run time, but nothing in the source
//! *assigns* a constructor result to it — it is `[lindex $args 0]`, guarded
//! by a runtime `info object isa` test.  The analyser's
//! `instance_classes` therefore has no binding for it, and the reference
//! scan ([`crate::references::find_obj_method_call_sites`]) correctly does
//! not match the site.  An edit set that touched only the declaration would,
//! applied and run under both interpreters, give
//! `unknown method "X": must be Get, GetX, Y or destroy`.
//!
//! The receiver's class cannot be *proved* to be this class — and it cannot
//! be proved *not* to be, either.  So the rename is refused.
//!
//! ## Computed member names
//!
//! `$obj $m` on a receiver that *is* an instance of the renamed class, and
//! `my $m` inside the class's own bodies, dispatch a member whose name is
//! run-time data.  No edit can keep such a site consistent with a renamed
//! declaration, and no analysis can rule out that it names the member being
//! renamed.
//!
//! ## Export lists that cannot be located
//!
//! `export`/`unexport`/`filter` name a method (the registry's
//! [`tcl_registry::MemberRefKind::Method`] members).  Leaving `export Foo`
//! behind after renaming `Foo` to `Bar` really does break the program —
//! tclsh 9.0.4 / 8.6.16, identically: `$a Bar` then answers `unknown method
//! "Bar": must be destroy`, because the renamed method is no longer
//! exported.  Rename rewrites those words ([`crate::references::
//! member_reference_spans`]); when the analyser recorded such a member for
//! the renamed name but the grammar-driven scan cannot find a rewritable
//! word for it (an `oo::define` block the class record does not span), the
//! rename is refused rather than emitted incomplete.
//!
//! ## Ambiguous object commands
//!
//! `CLASS create NAME` binds `NAME` in the *creation site's* namespace, so
//! `::a::Factory create rex` and `::b::Widget create rex` are two different
//! commands.  Attribution is namespace-scoped (see
//! [`crate::references::CommandReceivers`]); when two *different* classes
//! bind the very same qualified object-command name, no static rule can say
//! which one a later `rex make` reaches, and the rename is refused.
//!
//! ## Namespace variables whose occurrences are not enumerable
//!
//! The workspace namespace-variable tier renames `$::ns::v` across every
//! document.  A document that computes a variable name
//! ([`tcl_compiler::dynamic_names::names_a_dynamic_variable`]) in a
//! registry-declared variable-name argument position
//! ([`tcl_registry::ArgRole::VarWrite`] / [`tcl_registry::ArgRole::VarRead`],
//! or the [`tcl_registry::ArgRole::VarCell`] an `upvar` links)
//! may be naming the very cell being renamed, with no word to rewrite — so
//! a rename that would touch that namespace is refused.
//!
//! The refusal is decided **per site**, not per document: a
//! word's written text bounds the names it can produce, because a
//! substitution can evaluate to anything but the literal characters around it
//! cannot change.  `set ::other::$n 1` therefore stops refusing a rename of
//! `::ns::v` — nothing that word can spell is under `::ns` — while `variable
//! $n` inside `::ns` still refuses.  See
//! [`namespace_variable_rename_hazard`] for the bound and what stays outside
//! it.
//!
//! # No command names here
//!
//! Every command-level fact this module uses comes from the registry: the
//! self-dispatch keyword ([`crate::definition::method_dispatch_keyword_in`]),
//! the definition-body member grammar (`definition_body` /
//! [`tcl_registry::MemberRefKind`]), the same-frame and frame-shifted body
//! roles ([`crate::references::nested_dispatch_regions`]), and the
//! variable-name argument roles.  There is no command-name string match in
//! this file.

pub use crate::member_sites::ObjectHints;
use rustc_hash::FxHashSet;
use tcl_compiler::analyser::{AnalysisResult, MemberSide};
use tcl_compiler::segmenter::SegmentedCommand;
use tcl_lexer::{LineIndex, Span, TokenType};

use crate::definition::LspRange;
use crate::definition::span_to_range;
use crate::references::{
    DispatchScan, MAX_DISPATCH_SCAN_DEPTH, collect_member_bodies_scoped, dispatch_scan_regions,
    strip_outer_braces, strip_var_decoration,
};

/// A refused rename: why, and (when there is one) the offending site.
///
/// The server turns this into an LSP error response, so the editor shows the
/// reason instead of applying a partial edit set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameRefusal {
    /// Precise, user-facing explanation — names the shape that could not be
    /// proved safe, so the user can decide what to do about it.
    pub reason: String,
    /// The site the refusal is about, when it is a single place in the
    /// document the request was issued against.
    pub range: Option<LspRange>,
}

impl RenameRefusal {
    fn new(reason: String, source: &str, line_index: &LineIndex, span: Option<Span>) -> Self {
        Self {
            reason,
            range: span.map(|s| span_to_range(source, line_index, s)),
        }
    }

    /// The refusal with the file and the line of its site in the reason. The
    /// site is in the document `uri`.
    #[must_use]
    pub fn placed_in(self, uri: &str) -> Self {
        let Some(range) = self.range else {
            return self;
        };
        let name = uri.rsplit('/').next().unwrap_or(uri);
        let line = range.start_line + 1;
        let reason = self.reason.trim_end_matches('.');
        Self {
            reason: format!("{reason} ({name}, line {line})."),
            range: None,
        }
    }

    /// [`Self::new`] for the sibling gates that live in their own modules
    /// ([`crate::namespace_rename`]) — one constructor, so every refusal
    /// resolves its span against the document it came from the same way.
    #[must_use]
    pub fn at(reason: String, source: &str, line_index: &LineIndex, span: Option<Span>) -> Self {
        Self::new(reason, source, line_index, span)
    }
}

/// The member rename a [`method_rename_hazard`] check is about.
#[derive(Debug, Clone, Copy)]
pub struct MethodRenameTarget<'a> {
    /// Every class in the rename's override family, fully qualified — the
    /// set whose declarations the edit set rewrites.
    pub family: &'a [String],
    /// The member name being renamed.
    pub method: &'a str,
    /// Which dispatch table the member lives in — a `classmethod` is never
    /// reached through an instance receiver.
    pub is_classmethod: bool,
    /// The name the user asked for.
    ///
    /// Needed because some *destinations* are unsafe even when the member and
    /// its dispatches are: renaming a member whose declaration site is a
    /// `renamemethod`'s destination word rewrites that word, and for some names
    /// the result is a class definition real Tcl refuses to run
    /// ([`renamed_member_would_abort`]).
    pub new_name: &'a str,
    /// The analysis of this document alone, when the one that is checked also
    /// holds the classes of other files.
    pub alone: Option<&'a AnalysisResult>,
    /// What the other files of the program do with objects.
    pub elsewhere: &'a [&'a ObjectHints],
}

/// Whether renaming `target`'s member is unsafe **in this document**.
///
/// Called once per document the rename would touch (the request's own
/// document plus every family / consumer document the cross-file path
/// visits), so a hazard anywhere in the workspace refuses the whole rename.
#[must_use]
pub fn method_rename_hazard(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    target: MethodRenameTarget<'_>,
    line_index: &LineIndex,
) -> Option<RenameRefusal> {
    computed_member_declaration(source, analysis, target, line_index)
        .or_else(|| replaces_object_method(source, analysis, target, line_index))
        .or_else(|| unlocatable_member_reference(source, dialect, analysis, target, line_index))
        .or_else(|| renamed_member_would_abort(source, analysis, target, line_index))
        .or_else(|| dispatch_hazard(source, dialect, analysis, target, line_index))
        .or_else(|| ambiguous_object_command(source, analysis, target, line_index))
        .or_else(|| unproven_member_site(source, dialect, analysis, target, line_index))
}

/// A word that may name the member though nothing proves it
/// ([`crate::member_sites`]).
fn unproven_member_site(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    target: MethodRenameTarget<'_>,
    line_index: &LineIndex,
) -> Option<RenameRefusal> {
    target.family.iter().find_map(|class_q| {
        let member = crate::member_sites::Member {
            class_q,
            name: target.method,
            is_classmethod: target.is_classmethod,
        };
        let (span, reason) =
            crate::member_sites::method_sites(source, dialect, analysis, member, target.elsewhere)
                .unclear?;
        Some(RenameRefusal::new(
            format!("cannot rename `{}`: {reason}", target.method),
            source,
            line_index,
            Some(span),
        ))
    })
}

/// A word that may call the procedure though the analyser ties it to nothing:
/// a word of a class definition that the grammar does not know, which Tcl
/// looks up in the definition namespace, or a call by the same name in a
/// program that sets a `namespace path` it computes.
pub(crate) fn unproven_procedure_call(
    source: &str,
    analysis: &AnalysisResult,
    proc_def: &tcl_compiler::analyser::ProcDef,
    line_index: &LineIndex,
) -> Option<RenameRefusal> {
    let dialect = crate::profile_for_dialect(&analysis.dialect);
    let document = crate::member_sites::Document::new(source, dialect, analysis);
    let name = tcl_syntax::naming::key_tail(&proc_def.qualified_name);
    let site = undefined_definition_word(document, name).or_else(|| {
        let call = analysis
            .command_invocations
            .iter()
            .find(|call| call.name == name && !document.is_known_command(name, call.range.start()))?
            .range;
        document
            .commands()
            .iter()
            .any(|command| sets_computed_path(document, command))
            .then_some(call)
    })?;
    Some(RenameRefusal::new(
        format!(
            "cannot rename `{name}`: another word `{name}` may call it, and nothing proves which \
             command that word finds."
        ),
        source,
        line_index,
        Some(site),
    ))
}

/// The first word `name` that stands where a class definition expects one of
/// its own words, and is neither one nor a command that the document defines.
fn undefined_definition_word(
    document: crate::member_sites::Document<'_>,
    name: &str,
) -> Option<Span> {
    let analysis = document.analysis;
    analysis.all_classes.iter().find_map(|(class_q, class)| {
        let grammar = document.grammar(class_q);
        crate::references::class_definition_statements(
            document.source,
            document.dialect,
            analysis,
            class,
        )
        .into_iter()
        .find_map(|(statement, at)| {
            let (word, token) = crate::member_sites::literal(&statement, at)?;
            (word == name
                && grammar.is_none_or(|grammar| grammar.member(word).is_none())
                && !document.is_known_command(word, token.span.start()))
            .then_some(token.span)
        })
    })
}

/// Whether `command` is a `namespace path` whose list is not written out.
fn sets_computed_path(
    document: crate::member_sites::Document<'_>,
    command: &SegmentedCommand,
) -> bool {
    let args: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
    document
        .registry
        .resolve_call(
            command.name(),
            &args,
            Some(document.dialect.surface_query()),
        )
        .is_some_and(|call| {
            call.analyser_hook == Some(tcl_registry::hooks::AnalyserHookId::NamespacePath)
        })
        && command
            .argv
            .iter()
            .skip(2)
            .any(|token| token.kind != TokenType::Str)
        && args[1..]
            .iter()
            .any(|word| tcl_compiler::naming::is_dynamic_word(word))
}

/// A declaration whose name word is computed (`method $m …` in a loop over
/// `{start stop}`): rewriting that word would rename every method it declares.
fn computed_member_declaration(
    source: &str,
    analysis: &AnalysisResult,
    target: MethodRenameTarget<'_>,
    line_index: &LineIndex,
) -> Option<RenameRefusal> {
    let span = target.family.iter().find_map(|class_q| {
        let class = analysis.all_classes.get(class_q)?;
        let table = if target.is_classmethod {
            &class.class_methods
        } else {
            &class.methods
        };
        table
            .get(target.method)
            .map(|m| m.name_span)
            .filter(|span| crate::loop_names::is_computed_word(source, *span))
    })?;
    Some(RenameRefusal::new(
        format!(
            "cannot rename `{method}`: its declaration takes the name from a value computed at \
             run time, so there is no written name to change.",
            method = target.method,
        ),
        source,
        line_index,
        Some(span),
    ))
}

/// The new name is already a method installed on the class's own object by
/// `oo::objdefine C method …`; both live in one table, so one replaces the other.
fn replaces_object_method(
    source: &str,
    analysis: &AnalysisResult,
    target: MethodRenameTarget<'_>,
    line_index: &LineIndex,
) -> Option<RenameRefusal> {
    if !target.is_classmethod {
        return None;
    }
    let class_q = target.family.iter().find(|class_q| {
        crate::workspace_index::class_object_method_names(analysis, class_q)
            .iter()
            .any(|name| name == target.new_name)
    })?;
    Some(RenameRefusal::new(
        format!(
            "`{new}` is already a method of the object `{class_q}`; renaming `{method}` to it \
             would replace that method",
            new = target.new_name,
            method = target.method,
        ),
        source,
        line_index,
        analysis
            .all_classes
            .get(class_q)
            .and_then(|class| class.class_methods.get(target.method))
            .map(|m| m.name_span),
    ))
}

/// The requested new name would turn a `renamemethod` in this document into one
/// that **aborts the whole class definition**.
///
/// A moved member's declaration site *is* the `renamemethod`'s destination word
/// (that is what makes the arrived member navigable at all), so renaming it
/// rewrites that word and nothing else — `renamemethod old new` becomes
/// `renamemethod old X`. Two values of `X` are fatal, and both are the shapes
/// `W315` already diagnoses, so the gate must refuse rather than answer with
/// edits that make the class invalid:
///
/// ```tcl
/// oo::class create ::C { method old {} {…} ; renamemethod old old }
/// ;# -> cannot rename method to itself           (no class is created)
/// oo::class create ::C { method old {} {…} ; method sib {} {…}
///                        renamemethod old sib }
/// ;# -> method called sib already exists         (no class is created)
/// ```
///
/// The mirror direction counts too: renaming an ordinary sibling *into* the
/// name a later `renamemethod` needs free produces the identical collision at
/// that `renamemethod`'s site.
///
/// Both readings come from [`RenamedMember`], the record the member walker
/// captured at the move — the *same* fold that decided whether to emit `W315`
/// there. Gate and diagnostic therefore cannot disagree about which bodies run.
/// Because the snapshot is taken at the move's own point in the body, order is
/// honoured exactly as the interpreter honours it: a destination deleted
/// earlier is free, and a name declared *after* the `renamemethod` never
/// collides with it (both pinned on tclsh 9.0.4 and 8.6.14).
fn renamed_member_would_abort(
    source: &str,
    analysis: &AnalysisResult,
    target: MethodRenameTarget<'_>,
    line_index: &LineIndex,
) -> Option<RenameRefusal> {
    for class_q in target.family {
        let Some(class_def) = analysis.all_classes.get(class_q) else {
            continue;
        };
        // A `renamemethod` acts on exactly one of the class's two method
        // tables, and so does the member being renamed — so a move on the
        // *other* side is not evidence about this rename at all. Without this
        // filter an instance-side `renamemethod old same` would refuse an
        // unrelated class-side `self method same` -> `old`, which real Tcl
        // runs happily. Oracle, byte-identical on 9.0.4 and 8.6.14:
        //
        //   oo::class create ::P2 { method old {} { return inst-old }
        //                           renamemethod old same
        //                           self { method old {} { return cls-old } } }
        //   info class methods ::P2   ;# -> same    [::P2 new] same -> inst-old
        //   info object methods ::P2  ;# -> old     ::P2 old        -> cls-old
        //
        // The `W315` consumer of these same records needs no equivalent filter:
        // the walker builds each record at its own move site, against that
        // side's table only, so it never sees the other side's names.
        let target_side = if target.is_classmethod {
            MemberSide::ClassObject
        } else {
            MemberSide::Instance
        };
        for moved in class_def
            .renamed_members
            .iter()
            .filter(|moved| moved.side == target_side)
        {
            // The cursor is on the moved member itself: renaming it rewrites
            // this `renamemethod`'s destination word.
            if moved.destination == target.method
                && let Some(kind) = moved.abort_if_renamed_to(target.new_name)
            {
                return Some(RenameRefusal::new(
                    abort_refusal_reason(kind, target, &moved.source, class_q),
                    source,
                    line_index,
                    Some(moved.destination_span),
                ));
            }
            // The mirror: an ordinary member renamed into the destination this
            // move needs free.
            if moved.collides_with_renaming(target.method, target.new_name) {
                return Some(RenameRefusal::new(
                    format!(
                        "cannot rename `{method}` to `{new}`: class `{class_q}` renames \
                         `{src}` to `{new}` later in the same definition body, so a member \
                         already called `{new}` at that point makes the whole definition \
                         fail with `method called {new} already exists` — no class is \
                         created at all.",
                        method = target.method,
                        new = target.new_name,
                        src = moved.source,
                    ),
                    source,
                    line_index,
                    Some(moved.destination_span),
                ));
            }
        }
    }
    None
}

/// The user-facing reason for a refused rename of a moved member, naming the
/// interpreter error the edit would cause.
fn abort_refusal_reason(
    kind: tcl_compiler::analyser::DefinitionAbortKind,
    target: MethodRenameTarget<'_>,
    source_name: &str,
    class_q: &str,
) -> String {
    let new = target.new_name;
    match kind {
        tcl_compiler::analyser::DefinitionAbortKind::RenameToItself => format!(
            "cannot rename `{method}` to `{new}`: `{method}` is declared by a \
             `renamemethod {source_name} {method}` in class `{class_q}`, so the edit would \
             make it `renamemethod {new} {new}` — which fails with `cannot rename method to \
             itself` and creates no class at all.",
            method = target.method,
        ),
        _ => format!(
            "cannot rename `{method}` to `{new}`: `{method}` is declared by a \
             `renamemethod {source_name} {method}` in class `{class_q}`, and `{new}` is \
             already a member on that side at that point — the edit would fail with `method \
             called {new} already exists` and creates no class at all.",
            method = target.method,
        ),
    }
}

/// A `MemberRefKind::Method` word the analyser recorded for the renamed
/// member (`export X`, `unexport X`, `filter X`) that the grammar-driven
/// span scan cannot find a rewritable word for.
///
/// The two halves disagreeing means the edit set would leave a stale
/// method-name word behind, and that word is load-bearing: an `export`
/// naming a method that no longer exists leaves the *renamed* method
/// unexported, so every `$obj NewName` call fails (`unknown method "Bar":
/// must be destroy` on tclsh 9.0.4 and 8.6.16 alike).
fn unlocatable_member_reference(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    target: MethodRenameTarget<'_>,
    line_index: &LineIndex,
) -> Option<RenameRefusal> {
    // A word that another file writes is found when that file is checked.
    let analysis = target.alone.unwrap_or(analysis);
    for class_q in target.family {
        let Some(class_def) = analysis.all_classes.get(class_q) else {
            continue;
        };
        // The word is load-bearing wherever it was written: a `self export X` /
        // `self filter X` left behind breaks the class command's dispatch of
        // the renamed member exactly as an unwrapped one breaks an instance's.
        let sides = crate::references::WordSides::of_member(
            class_def,
            target.method,
            target.is_classmethod,
        );
        let on_instances = class_def.exports.contains(target.method)
            || class_def.unexports.contains(target.method)
            || class_def.filters.iter().any(|f| f == target.method);
        let on_class = class_def.class_exports.contains(target.method)
            || class_def.class_unexports.contains(target.method)
            || class_def.class_filters.iter().any(|f| f == target.method);
        let recorded = sides.instance && on_instances || sides.class_object && on_class;
        if !recorded {
            continue;
        }
        if crate::references::member_reference_spans(
            source,
            dialect,
            analysis,
            class_def,
            target.method,
            sides,
        )
        .is_empty()
        {
            return Some(RenameRefusal::new(
                format!(
                    "cannot rename `{method}`: class `{class_q}` declares an export / \
                     unexport / filter naming it, but the declaring word is outside the \
                     class body this document records, so the rename cannot rewrite it. \
                     Leaving it behind would leave `{method}` unexported and break every \
                     call to the renamed member.",
                    method = target.method,
                ),
                source,
                line_index,
                None,
            ));
        }
    }
    None
}

/// Two different classes binding the very same **qualified** object-command
/// name (`::a::Factory create rex` and `::a::Widget create rex`).
///
/// Namespace scoping tells `::a::rex` from `::b::rex`, but two
/// creations of the same qualified name are genuinely indistinguishable: a
/// later `rex make` reaches whichever creation ran last, which is a runtime
/// fact.  Rewriting either class's `make` would rewrite call sites that may
/// belong to the other, so the rename is refused.
fn ambiguous_object_command(
    source: &str,
    analysis: &AnalysisResult,
    target: MethodRenameTarget<'_>,
    line_index: &LineIndex,
) -> Option<RenameRefusal> {
    let family: FxHashSet<&str> = target.family.iter().map(String::as_str).collect();
    for binding in &analysis.instance_command_bindings {
        if !family.contains(binding.class_q.as_str()) {
            continue;
        }
        let clashes = analysis.instance_command_bindings.iter().any(|other| {
            other.qualified_name == binding.qualified_name && other.class_q != binding.class_q
        });
        if clashes {
            return Some(RenameRefusal::new(
                format!(
                    "cannot rename `{method}`: the object command `{cmd}` is created by \
                     more than one class in this workspace, so which class a `{tail} \
                     {method}` call dispatches to is a runtime fact this rename cannot \
                     resolve.",
                    method = target.method,
                    cmd = binding.qualified_name,
                    tail = tail_of(&binding.qualified_name),
                ),
                source,
                line_index,
                None,
            ));
        }
    }
    None
}

fn tail_of(qualified: &str) -> &str {
    std::str::from_utf8(tcl_syntax::naming::written_command_tail(
        qualified.as_bytes(),
    ))
    .unwrap_or(qualified)
}

/// A dispatch site this rename can neither rewrite nor rule out.
///
/// * **untracked receiver, literal member word** — `$v METHOD`, where `v`
///   has no class binding at all (`$args X` / `$other X`).  The
///   receiver may be an instance of the renamed class; nothing in the
///   source says it isn't.
/// * **computed member word on a receiver of this family** — `$v $m` /
///   `[$v [pick]]`, where `v` *is* bound to a family class.  The member the
///   site names is run-time data.
/// * **computed member word on `my`** — the same, through the registry's own
///   self-dispatch keyword, inside a family class's own bodies.
///
/// A receiver bound to some *other* class is not a hazard: its dispatch
/// provably reaches that class's table, not this one, so the ordinary
/// reference scan's decision to skip it is sound.
fn dispatch_hazard(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    target: MethodRenameTarget<'_>,
    line_index: &LineIndex,
) -> Option<RenameRefusal> {
    let hierarchy = analysis.class_hierarchy();
    let family: FxHashSet<&str> = target.family.iter().map(String::as_str).collect();
    let in_family = |class: &str| -> bool {
        family.contains(class)
            || hierarchy
                .method_target(class, target.method)
                .is_some_and(|owner| family.contains(owner))
    };

    let mut hazard: Option<(Span, &'static str)> = None;
    let mut visit = |cmd: &SegmentedCommand| {
        if hazard.is_some() {
            return;
        }
        let (Some(head), Some(member)) = (cmd.argv.first(), cmd.argv.get(1)) else {
            return;
        };
        let Some(head_text) = slice(source, head.span) else {
            return;
        };
        let computed_member = matches!(member.kind, TokenType::Var | TokenType::Cmd);
        if head.kind == TokenType::Var {
            let Some(receiver) = strip_var_decoration(head_text) else {
                return;
            };
            // The receiver's class binding: the analyser's `instance_classes`
            // walk first, then the object-type lattice's scope-keyed map — a
            // **singleton** there is the same sound fact the reference scan
            // rewrites through, so a site the scan covers is
            // no hazard and a site provably of a *different* class is not
            // either.  A multi-class or absent lattice binding stays the
            // untracked-receiver refusal: widening an abstention into "not
            // family" would silence the gate that keeps this rename honest.
            let bound_class = analysis.instance_classes.get(receiver).or_else(|| {
                crate::definition::lattice_singleton_class(analysis, receiver, head.span.start())
            });
            match bound_class {
                // Receiver bound to a class: only a computed member word is
                // a hazard, and only when that class's dispatch really can
                // reach the member being renamed.
                Some(class) => {
                    // An instance receiver never reaches a `classmethod` —
                    // TclOO puts a classmethod on the class object's own
                    // class, which no instance's MRO walks — so a computed
                    // member name here cannot be the one being renamed.
                    if !target.is_classmethod && computed_member && in_family(class) {
                        hazard = Some((member.span, "computed-member"));
                    }
                }
                // Receiver of unknown class: a literal word naming the
                // renamed member is the idx-79 shape.
                None => {
                    if !target.is_classmethod
                        && !computed_member
                        && slice(source, member.span) == Some(target.method)
                    {
                        hazard = Some((member.span, "untracked-receiver"));
                    }
                }
            }
        }
    };

    walk_document(source, dialect, analysis, &mut visit);
    if hazard.is_none() {
        walk_self_dispatch(source, dialect, analysis, target, &mut |span| {
            hazard = Some((span, "computed-member"));
        });
    }

    let (span, kind) = hazard?;
    let written = slice(source, span).unwrap_or("");
    let reason = if kind == "untracked-receiver" {
        format!(
            "cannot rename `{method}`: `{site}` is dispatched here on a receiver whose \
             class is not tracked, so the rename can neither prove this call reaches \
             `{method}` nor prove it does not. Rewriting only the declaration would \
             leave this call naming a member that no longer exists.",
            method = target.method,
            site = written,
        )
    } else {
        format!(
            "cannot rename `{method}`: a member name computed at run time is dispatched \
             here on a receiver of this class, so no edit can keep this call consistent \
             with the renamed declaration.",
            method = target.method,
        )
    };
    Some(RenameRefusal::new(reason, source, line_index, Some(span)))
}

/// Run `visit` over every command in every region of the document a dispatch
/// can be written in — the top-level stream, every proc body, and every
/// class member body, descending both same-frame and frame-shifted nested
/// regions exactly as the reference scan does.
///
/// Shared with [`crate::namespace_rename`] so the two rename gates scan the
/// same regions — a gate that visits fewer regions than its edit collector is
/// a hollow guarantee.
pub(crate) fn walk_document(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    visit: &mut impl FnMut(&SegmentedCommand),
) {
    let document = DispatchScan::new(source, dialect);
    walk_region(&document, 0, source.len(), 0, visit);
    let replaced = analysis.superseded_procs.values().flatten();
    for proc_def in analysis.all_procs.values().chain(replaced) {
        walk_body(&document, proc_def.body_span, visit);
    }
    for class_def in analysis.all_classes.values() {
        for m in class_def
            .methods
            .values()
            .chain(class_def.class_methods.values())
            .chain(class_def.constructors.iter())
            .chain(class_def.destructor.iter())
        {
            walk_body(&document, m.body_span, visit);
        }
    }
}

/// `my $computed` inside a family class's own member bodies — the
/// self-dispatch counterpart of the `$obj $computed` hazard, recognised
/// through the registry's own dispatch-keyword table rather than a literal
/// `my` comparison.
fn walk_self_dispatch(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    target: MethodRenameTarget<'_>,
    hit: &mut impl FnMut(Span),
) {
    let document = DispatchScan::new(source, dialect);
    let mut found: Option<Span> = None;
    for class_q in target.family {
        let Some(class_def) = analysis.all_classes.get(class_q) else {
            continue;
        };
        for body in collect_member_bodies_scoped(class_def, target.is_classmethod) {
            walk_body(&document, body, &mut |cmd: &SegmentedCommand| {
                if found.is_some() {
                    return;
                }
                let (Some(head), Some(member)) = (cmd.argv.first(), cmd.argv.get(1)) else {
                    return;
                };
                if !matches!(member.kind, TokenType::Var | TokenType::Cmd) {
                    return;
                }
                let Some(head_text) = slice(source, head.span) else {
                    return;
                };
                if crate::definition::method_dispatch_keyword_in(dialect, head_text)
                    == Some(tcl_registry::registry::MethodDispatchKind::SelfDispatch)
                {
                    found = Some(member.span);
                }
            });
        }
    }
    if let Some(span) = found {
        hit(span);
    }
}

pub(crate) fn walk_body(
    document: &DispatchScan<'_>,
    body_span: Span,
    visit: &mut impl FnMut(&SegmentedCommand),
) {
    if body_span.is_empty() {
        return;
    }
    let (start, end) = strip_outer_braces(document.source, body_span);
    if start >= end {
        return;
    }
    walk_region(document, start, end, 0, visit);
}

fn walk_region(
    document: &DispatchScan<'_>,
    start: usize,
    end: usize,
    depth: u32,
    visit: &mut impl FnMut(&SegmentedCommand),
) {
    use tcl_compiler::segmenter::segment_commands_with_offset_and_config;
    let source = document.source;
    if start >= end || MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
        return;
    }
    let Some(region) = source.get(start..end) else {
        return;
    };
    let commands = segment_commands_with_offset_and_config(
        region,
        u32::try_from(start).unwrap_or(0),
        tcl_lexer::LexerConfig::from_grammar(document.dialect.grammar),
    );
    for cmd in &commands {
        visit(cmd);
        for (inner_start, inner_end) in dispatch_scan_regions(document, cmd) {
            walk_region(document, inner_start, inner_end, depth + 1, visit);
        }
    }
}

fn slice(source: &str, span: Span) -> Option<&str> {
    source.get(span.start() as usize..span.end() as usize)
}

/// Whether a **namespace-variable** rename must be refused because this
/// document computes a variable name that could be the cell being renamed.
///
/// The cross-document namespace-variable rename enumerates occurrences by
/// name: the declaration, every alias Tcl treats as the same cell
/// (`variable` / `global` / `namespace upvar`), and every `::`-qualified
/// occurrence.  A **computed** name in a variable-name argument position
/// (`set ::ns::$n 1`, `variable $n`, `namespace upvar ::ns $n local`) names
/// a cell no enumeration can predict, so a rename that touches that
/// namespace cannot be completed from source edits.
///
/// Which argument of which command names a variable is the registry's
/// answer ([`tcl_registry::ArgRole::VarWrite`] /
/// [`tcl_registry::ArgRole::VarRead`] / [`tcl_registry::ArgRole::VarCell`],
/// so `upvar #0 $n local` counts too); whether a word is computed is
/// [`tcl_compiler::dynamic_names::names_a_dynamic_variable`]'s.  No command
/// name is matched here.
///
/// # Per-site provenance
///
/// The refusal is **per site**, not per document: a dynamic word refuses only
/// when it can be proved *unprovable* — when the names it can produce include
/// a spelling of this cell.  A word's written text already bounds that set,
/// because a substitution can evaluate to anything but the literal characters
/// around it cannot change, so
/// [`tcl_compiler::dynamic_names::dynamic_variable_word_can_spell`] treats the
/// word as a pattern and the cell's spellings as the candidates.  `set
/// ::other::$n 1` beside a rename of `::ns::v` does not refuse; `variable
/// $n` inside `::ns` does, which the oracle bears out
/// (`namespace eval ns { variable v 1; proc bump {n} {variable $n; set $n 2} }`
/// really does reach the cell through `ns::bump v`).
///
/// Abstain-toward-refuse is unchanged — the predicate answers "could spell it"
/// for everything it cannot rule out.
///
/// # Per-site value provenance
///
/// A lone `$n` is a bare wildcard, so the text bound alone rules nothing out.
/// The *value* set can: the analyser resolves each computed name word through
/// the constant lattice that **dominates** it and carries the answer out on
/// [`AnalysisResult::dynamic_variable_names`](tcl_compiler::analyser::AnalysisResult::dynamic_variable_names),
/// so `namespace eval ::ns { variable v 1; proc p {} { set n other; set $n 2 } }`
/// does not refuse a rename of `::ns::v` — that `$n` is provably `other`.
///
/// Narrowing only ([`site_resolution_rules_out`]): a site whose resolution is
/// branch-dependent or parameter-fed, and a site the walk never reached, keep
/// refusing.  The residual is everything the dominating
/// -constant lattice does not track — a value from a `[…]` substitution, a
/// caller-supplied parameter, an `upvar`-aliased name.
#[must_use]
pub fn namespace_variable_rename_hazard(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    cell: &str,
    line_index: &LineIndex,
) -> Option<RenameRefusal> {
    let registry = crate::registry_for_dialect_profile(dialect);
    let mut hazard: Option<Span> = None;
    let mut visit = |cmd: &SegmentedCommand| {
        if hazard.is_some() {
            return;
        }
        let Some(cmd_name) = cmd.texts.first() else {
            return;
        };
        let args: Vec<&str> = cmd.texts.iter().skip(1).map(String::as_str).collect();
        for role in [
            tcl_registry::ArgRole::VarWrite,
            tcl_registry::ArgRole::VarRead,
            tcl_registry::ArgRole::VarCell,
        ] {
            for idx in registry.arg_indices_for_role(cmd_name, &args, role) {
                let Some(word) = args.get(idx) else {
                    continue;
                };
                if !tcl_compiler::dynamic_names::names_a_dynamic_variable(word) {
                    continue;
                }
                // Per-site provenance: a word that provably cannot spell this
                // cell is not a hazard for *this* rename, however dynamic it
                // is.
                if !tcl_compiler::dynamic_names::dynamic_variable_word_can_spell(
                    word,
                    cell,
                    tcl_lexer::LexerConfig::from_grammar(dialect.grammar),
                ) {
                    continue;
                }
                let Some(tok) = cmd.argv.get(idx + 1) else {
                    continue;
                };
                // …and neither is one whose *value* the analyser proved:
                // `set n other; set $n 2` names `other` at that site, never
                // this cell, however wildcard the text is.
                // Narrowing only — a site with no recorded resolution, or one
                // the analyser's walk never reached, keeps refusing.
                if site_resolution_rules_out(analysis, tok.span, cell, dialect) {
                    continue;
                }
                hazard = Some(tok.span);
                return;
            }
        }
    };
    walk_document(source, dialect, analysis, &mut visit);
    let span = hazard?;
    let written = slice(source, span).unwrap_or("");
    Some(RenameRefusal::new(
        format!(
            "cannot rename `{cell}`: this document names a variable through a value \
             computed at run time (`{written}`), which may be this very cell — there is \
             no word to rewrite, so the rename cannot be completed from source edits.",
        ),
        source,
        line_index,
        Some(span),
    ))
}

/// Whether the analyser's per-site provenance proves the dynamic name word at
/// `span` cannot spell `cell`.
///
/// The word's *text* bounds the names it can produce, but a bare `$n` is a
/// lone wildcard and bounds nothing.  The analyser knows more while it walks:
/// `Scope::lookup_dominating_const_string` resolves that `$n` to the constant
/// that dominates the site, and
/// [`AnalysisResult::dynamic_variable_names`](tcl_compiler::analyser::AnalysisResult::dynamic_variable_names)
/// carries the answer out.  A resolved site is re-asked the same textual
/// question with the substitution replaced by its value, so one rule decides
/// "can this word spell this cell" for both.
///
/// One-directional by construction: `false` for a site with no row, and for a
/// row whose resolution is `None` (branch-dependent, parameter-fed, or a `[…]`
/// substitution).  A gate that only skips on `true` therefore never accepts
/// more than the text-only bound did.
fn site_resolution_rules_out(
    analysis: &AnalysisResult,
    span: Span,
    cell: &str,
    dialect: &'static tcl_dialect::DialectProfile,
) -> bool {
    analysis.dynamic_variable_names.iter().any(|site| {
        site.span == span
            && site.resolved.as_deref().is_some_and(|resolved| {
                !tcl_compiler::dynamic_names::dynamic_variable_word_can_spell(
                    resolved,
                    cell,
                    tcl_lexer::LexerConfig::from_grammar(dialect.grammar),
                )
            })
    })
}

/// Refuse a **variable** rename whose target's name can only be written
/// quoted — `{$n}` / `${$n}`, `{a b}` / `${a b}`, `{[gen]}`.
///
/// Such a variable is perfectly legal and is modelled as its own cell
/// (tclsh 9.0.4 / 8.6.14: `set {$n} v; info exists {$n}` → 1
/// while `info exists n` → 0).  What it is *not* is renameable by span
/// substitution, which is all the variable-rename edit builder does:
///
/// * the recorded spans cover a word's **content**, not its delimiters — the
///   `{$n}` definition span starts at the `{` and stops before the `}`, so
///   writing `q` over it yields `set q} 1`;
/// * whether the *new* name needs delimiters at all is a property of the new
///   name, so every occurrence would need its quoting recomputed — including
///   read sites spelt `${$n}`, whose `${…}` may or may not survive.
///
/// Guessing produces a script that no longer parses, so the rename is
/// refused with a typed reason.  A rename
/// **to** such a name never gets this far: `is_safe_symbol_name` already
/// rejects new names carrying `$` / whitespace / brackets.
#[must_use]
pub fn literal_name_variable_rename_refusal(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    line_index: &LineIndex,
) -> Option<RenameRefusal> {
    let off = crate::definition::byte_offset_at(line_index, source, line, character);
    let def = crate::definition::var_def_at_declaration_offset(&analysis.global_scope, off)?;
    if !tcl_syntax::naming::var_name_requires_quoting(&def.name) {
        return None;
    }
    Some(RenameRefusal::new(
        format!(
            "cannot rename `{name}`: the variable's name can only be written quoted \
             (`{{{name}}}` / `${{{name}}}`), so each occurrence carries delimiters that \
             are not part of the recorded name, and the delimiters a new name needs \
             depend on that new name. Rewriting the recorded spans would produce a \
             script that no longer parses, so the rename is refused rather than guessed.",
            name = def.name,
        ),
        source,
        line_index,
        Some(def.definition_span),
    ))
}

/// Refuse renaming a proc that an export-derived ensemble dispatches when no
/// `namespace export` pattern in force at a dispatch would admit the new
/// name (#2611).
///
/// `namespace eval tool { proc work …; namespace export wo*; namespace
/// ensemble create }` reaches `tool work` only because `wo*` matches `work`.
/// A glob names no proc, so rename leaves it alone, and after `work` → `job`
/// tclsh 8.6.18, 9.0.5 and 9.1.0 all answer `tool job` with `unknown
/// subcommand "job": namespace ::tool does not export any commands`. A
/// literal pattern spelling the old name is rewritten with the proc, and a
/// new name some pattern still matches stays exported, so both are safe.
/// The patterns in force at a call are read in load order
/// ([`tcl_compiler::analyser::namespace_exports::in_force_surely_at`]).
///
/// As everywhere in this gate, the rename must be proved safe: a pattern
/// that may be in force can make the call reach the old name, but only one
/// that surely is keeps the new name exported.  An export or `-clear` in
/// another proc's body is only possible, since nothing proves that body ran.
/// So `namespace export *` in a `proc widen` that is never called does not
/// admit `job` under `wo*` (tclsh 8.5.19 to 9.1.0: `unknown subcommand
/// "job"`), and a `namespace export -clear wo*` in such a proc still refuses
/// `job` under a top-level `*`, because calling that proc first makes the
/// renamed call fail the same way.
pub(crate) fn export_pattern_rename_refusal(
    source: &str,
    analysis: &AnalysisResult,
    line_index: &LineIndex,
    (qname, proc_def): (&str, &tcl_compiler::analyser::ProcDef),
    new_name: &str,
) -> Option<RenameRefusal> {
    use tcl_compiler::analyser::namespace_exports;
    use tcl_compiler::signature_scan::types::EnsembleSubcommandProvenance;

    let (ns, old_tail) = proc_def.qualified_name.rsplit_once("::")?;
    let ns = if ns.is_empty() { "::" } else { ns };
    let new_tail = new_name.rsplit("::").next().unwrap_or(new_name);
    analysis
        .command_invocations
        .iter()
        .filter(|inv| {
            inv.ensemble_dispatch == Some(EnsembleSubcommandProvenance::Exports)
                && crate::references::invocation_references_proc(analysis, inv, qname, proc_def)
        })
        .find_map(|inv| {
            let in_force = namespace_exports::in_force_surely_at(analysis, ns, inv.range.start());
            let pattern = namespace_exports::pattern_lost_by_rename(&in_force, old_tail, new_tail)?;
            Some(RenameRefusal::new(
                format!(
                    "`{ns}` exports `{old_tail}` to its ensemble through `namespace export \
                     {pattern}`, which does not match `{new_tail}`, so this ensemble call would \
                     fail after the rename"
                ),
                source,
                line_index,
                Some(inv.range),
            ))
        })
}

/// [`export_pattern_rename_refusal`] over the whole workspace: the export, the
/// ensemble and the call may each be in a different document. Refuses too when
/// a document calls the command through an ensemble in a way that only the
/// ensemble's own document can follow.
#[must_use]
pub fn workspace_export_pattern_rename_refusal(
    index: &crate::workspace_index::WorkspaceIndex,
    qualified: &str,
    new_name: &str,
) -> Option<RenameRefusal> {
    if let Some(uri) = index.unfollowed_ensemble_call(qualified) {
        return Some(RenameRefusal {
            reason: format!(
                "`{qualified}` is a subcommand of an ensemble that {} calls through `-parameters` \
                 or through another ensemble, and the calls there cannot be followed, so the \
                 rename could miss one",
                uri.rsplit('/').next().unwrap_or(uri)
            ),
            range: None,
        });
    }
    let lost = index.export_rename_break(qualified, new_name)?;
    let (ns, old_tail) = tcl_syntax::naming::key_holder_and_tail(qualified);
    let new_tail = new_name.rsplit("::").next().unwrap_or(new_name);
    Some(RenameRefusal {
        reason: format!(
            "`{ns}` exports `{old_tail}` to its ensemble through `namespace export {}`, which does \
             not match `{new_tail}`, so the ensemble call in {} would fail after the rename",
            lost.pattern,
            lost.uri.rsplit('/').next().unwrap_or(&lost.uri)
        ),
        range: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

    fn analyse(source: &str) -> AnalysisResult {
        analyse_as(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
    }

    fn analyse_as(source: &str, dialect: &'static tcl_dialect::DialectProfile) -> AnalysisResult {
        let mut a = Analyser::new();
        a.analyse(source, dialect.name).clone()
    }

    /// The body of an older text can end inside a letter of the newer one, or
    /// after its end.
    #[test]
    fn a_body_that_the_text_does_not_have_is_skipped() {
        let old = "oo::class create C {\n  method m {} {my other}\n}\n";
        let analysis = analyse(old);
        let dialect = crate::profile_for_dialect("tcl8.6");
        let end = analysis.all_classes["::C"].methods["m"].body_span.end() as usize;
        let inside_a_letter = format!("puts {{{}é}}\n", "x".repeat(end - 7));
        assert!(!inside_a_letter.is_char_boundary(end));
        for text in [inside_a_letter.as_str(), "puts 1\n"] {
            let mut heads = Vec::new();
            walk_document(text, dialect, &analysis, &mut |command| {
                heads.push(command.name().to_owned());
            });
            assert_eq!(heads, ["puts"], "{text}");
            let _ = ObjectHints::of(text, dialect, &analysis);
        }
        let body = Span::new(0, u32::try_from(end).unwrap());
        assert_eq!(slice(&inside_a_letter, body), None);
        assert_eq!(strip_outer_braces(&inside_a_letter, body), (0, 0));
    }

    fn hazard(source: &str, family: &[&str], method: &str, is_classmethod: bool) -> Option<String> {
        hazard_to(
            source,
            family,
            method,
            is_classmethod,
            "Renamed",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
    }

    /// [`hazard`] with the requested new name (and dialect) spelled out — the
    /// destination-sensitive arms need it.  `hazard` passes a name no fixture
    /// declares, so the destination arms stay silent for the older cases.
    fn hazard_to(
        source: &str,
        family: &[&str],
        method: &str,
        is_classmethod: bool,
        new_name: &str,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> Option<String> {
        let analysis = analyse_as(source, dialect);
        let owned: Vec<String> = family.iter().map(|s| (*s).to_string()).collect();
        method_rename_hazard(
            source,
            dialect,
            &analysis,
            MethodRenameTarget {
                family: &owned,
                method,
                is_classmethod,
                new_name,
                alone: None,
                elsewhere: &[],
            },
            &LineIndex::new(source),
        )
        .map(|r| r.reason)
    }

    /// The untracked-receiver hazard in its own shape.
    ///
    /// nico-robert/tomato's `Vector3d.tcl` copy-constructor: `$other` is
    /// `[lindex $args 0]` guarded by a runtime `info object isa` test, so it
    /// really is a `Vector3d` at run time (tclsh 9.0.4 / 8.6.16 both print
    /// `v2 = 7 9`) but the analyser has no binding for it.  An edit set
    /// touching only the declaration, applied and re-run, gives on both
    /// interpreters:
    ///
    /// ```text
    /// unknown method "X": must be Get, GetX, Y or destroy
    ///     while executing
    /// "$other X"
    /// ```
    ///
    /// FP guard: the gate must refuse.
    #[test]
    fn fp_refuses_a_method_dispatched_on_an_untracked_receiver() {
        let src = "oo::class create Vector3d {\n\
                   \x20   variable _x\n\
                   \x20   constructor {args} {\n\
                   \x20       set other [lindex $args 0]\n\
                   \x20       if {[info object isa typeof $other ::Vector3d]} {\n\
                   \x20           set _x [$other X]\n\
                   \x20       }\n\
                   \x20   }\n\
                   \x20   method X {} { return $_x }\n\
                   }\n";
        let reason = hazard(src, &["::Vector3d"], "X", false)
            .expect("an untracked `$other X` dispatch must refuse the rename");
        assert!(
            reason.contains("not tracked"),
            "refusal must name the untracked receiver: {reason}"
        );
    }

    /// FN guard: the ordinary, provable shape must still rename.  `$v` is
    /// bound by `set v [Dog new]`, so its dispatch is found and rewritten by
    /// the reference scan — nothing to refuse.
    #[test]
    fn fn_guard_allows_a_method_whose_receivers_are_all_tracked() {
        let src = "oo::class create Dog {\n\
                   \x20   method speak {} { return woof }\n\
                   }\n\
                   set v [Dog new]\n\
                   puts [$v speak]\n";
        assert_eq!(hazard(src, &["::Dog"], "speak", false), None);
    }

    /// FN guard: an untracked receiver dispatching some *other* member is not
    /// a hazard for this rename — refusing on it would block almost every
    /// real rename, and it cannot affect the member being renamed.
    #[test]
    fn fn_guard_allows_when_the_untracked_receiver_names_another_member() {
        let src = "oo::class create Dog {\n\
                   \x20   method speak {} { return woof }\n\
                   \x20   method walk {} { return ok }\n\
                   \x20   constructor {other} { $other walk }\n\
                   }\n";
        assert_eq!(hazard(src, &["::Dog"], "speak", false), None);
    }

    /// TN: a receiver tracked to an *unrelated* class provably dispatches
    /// that class's table, so a same-named member elsewhere is untouched and
    /// unblocked.  tclsh 9.0.4 / 8.6.16 confirm the two `speak`s are
    /// independent methods on independent objects.
    #[test]
    fn tn_allows_when_the_receiver_is_tracked_to_an_unrelated_class() {
        let src = "oo::class create Dog {\n\
                   \x20   method speak {} { return woof }\n\
                   }\n\
                   oo::class create Cat {\n\
                   \x20   method speak {} { return meow }\n\
                   }\n\
                   set c [Cat new]\n\
                   puts [$c speak]\n";
        assert_eq!(hazard(src, &["::Dog"], "speak", false), None);
    }

    /// FP guard: a member name computed at run time, dispatched on a receiver
    /// of this very class.  No edit can keep `$v $m` consistent with a
    /// renamed declaration, and nothing proves `$m` is not the renamed
    /// member.
    #[test]
    fn fp_refuses_a_computed_member_name_on_a_tracked_receiver() {
        let src = "oo::class create Dog {\n\
                   \x20   method speak {} { return woof }\n\
                   }\n\
                   set v [Dog new]\n\
                   set m speak\n\
                   puts [$v $m]\n";
        let reason = hazard(src, &["::Dog"], "speak", false)
            .expect("a computed member name on an instance of the class must refuse");
        assert!(
            reason.contains("computed at run time"),
            "refusal must name the computed dispatch: {reason}"
        );
    }

    /// FP guard: the same, through the registry's own self-dispatch keyword
    /// inside the class's own bodies (`my $m`) — recognised via
    /// [`crate::definition::method_dispatch_keyword_in`], never a literal
    /// `== "my"`.
    #[test]
    fn fp_refuses_a_computed_member_name_dispatched_through_my() {
        let src = "oo::class create Dog {\n\
                   \x20   method speak {} { return woof }\n\
                   \x20   method run {m} { my $m }\n\
                   }\n";
        let reason = hazard(src, &["::Dog"], "speak", false)
            .expect("a `my $m` dispatch inside the class must refuse");
        assert!(reason.contains("computed at run time"), "{reason}");
    }

    /// FN guard: a plain `my speak` is exactly what the reference scan finds
    /// and rewrites — never a refusal.
    #[test]
    fn fn_guard_allows_a_literal_my_dispatch() {
        let src = "oo::class create Dog {\n\
                   \x20   method speak {} { return woof }\n\
                   \x20   method run {} { my speak }\n\
                   }\n";
        assert_eq!(hazard(src, &["::Dog"], "speak", false), None);
    }

    /// FP guard, the object-command half: two classes binding the
    /// *same qualified* object command.  `::a::Factory create rex` twice over
    /// (here with two different classes in one namespace) leaves which class
    /// a later `rex make` reaches a runtime fact — the second `create`
    /// replaces the first command.
    #[test]
    fn fp_refuses_when_two_classes_bind_the_same_qualified_object_command() {
        let src = "namespace eval ::a {\n\
                   \x20   oo::class create Factory { method make {} { return f } }\n\
                   \x20   oo::class create Widget { method make {} { return w } }\n\
                   \x20   Factory create rex\n\
                   \x20   Widget create rex\n\
                   \x20   puts [rex make]\n\
                   }\n";
        let reason = hazard(src, &["::a::Factory"], "make", false)
            .expect("an object command bound by two classes must refuse");
        assert!(
            reason.contains("more than one class"),
            "refusal must name the ambiguity: {reason}"
        );
    }

    /// FN guard: the same bare name bound in *different* namespaces is not
    /// ambiguous at all — `::a::rex` and `::b::rex` are two distinct commands
    /// (tclsh 9.0.4 / 8.6.16: `rex make` inside `::a` prints `a-made`, inside
    /// `::b` prints `b-made`, and both object commands coexist).
    #[test]
    fn fn_guard_allows_same_bare_object_command_in_sibling_namespaces() {
        let src = "namespace eval ::a {\n\
                   \x20   oo::class create Factory { method make {} { return a } }\n\
                   \x20   Factory create rex\n\
                   }\n\
                   namespace eval ::b {\n\
                   \x20   oo::class create Widget { method make {} { return b } }\n\
                   \x20   Widget create rex\n\
                   }\n";
        assert_eq!(hazard(src, &["::a::Factory"], "make", false), None);
    }

    fn var_hazard(source: &str, cell: &str) -> Option<String> {
        let analysis = analyse(source);
        namespace_variable_rename_hazard(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            &analysis,
            cell,
            &LineIndex::new(source),
        )
        .map(|r| r.reason)
    }

    /// [`var_hazard`] under an explicitly named dialect.
    fn var_hazard_as(source: &str, cell: &str, dialect: &str) -> Option<String> {
        let analysis = analyse(source);
        namespace_variable_rename_hazard(
            source,
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            &analysis,
            cell,
            &LineIndex::new(source),
        )
        .map(|r| r.reason)
    }

    /// The rename gate reads a computed name's `${…}` extent under the
    /// **document's** close rule, not the 9.x default.
    ///
    /// The literal characters around a substitution are the whole bound this
    /// gate rests on, so the two release rules move the decision in opposite
    /// directions, and the caller holds the resolved profile either way:
    ///
    /// - **9.x** — `${a{b}c}` is one wildcard (the nesting rule consumes the
    ///   inner pair), which can spell any cell, so the rename is refused.
    /// - **8.x** — the name ends at the first `}`, leaving the wildcard
    ///   followed by the literal `c}`; no ordinary cell name ends that way, so
    ///   the word provably cannot reach `::ns::v` and the rename is safe.
    ///
    /// Reading an 8.x document with the 9.x default therefore refuses a rename
    /// that is provably safe. Oracle for the underlying split:
    /// `set {a{b}c} HIT; subst {${a{b}c}}` is `HIT` on tclsh 9.0.4 and
    /// `can't read "a{b"` on 8.6.16 (`Tcl_ParseVarName`, `tclParse.c:1315` vs
    /// `:1398`).
    #[test]
    fn the_computed_name_bound_follows_the_document_close_rule() {
        let src = "namespace eval ::ns {\n\
                   \x20   variable v 1\n\
                   \x20   proc p {} { set ${a{b}c} 2 }\n\
                   }\n";

        let reason = var_hazard_as(src, "::ns::v", "tcl9.0")
            .expect("9.x reads `${a{b}c}` as one wildcard, which can spell the cell");
        assert!(reason.contains("computed at run time"), "{reason}");

        assert_eq!(
            var_hazard_as(src, "::ns::v", "tcl8.6"),
            None,
            "8.x ends the name at the first `}}`, so the trailing literal `c}}` \
             puts `::ns::v` out of reach and the rename is safe",
        );

        // Control: with the 8.x remainder actually present in the cell name the
        // narrower pattern *does* match, so 8.x still refuses — the bound is a
        // narrowing, not a disabling.
        let reason = var_hazard_as(src, "::ns::xc}", "tcl8.6")
            .expect("`*c}` really can spell a cell ending in `c}`");
        assert!(reason.contains("computed at run time"), "{reason}");
    }

    /// FP guard: a computed variable name in a registry-declared variable-name
    /// argument position may be naming the very cell being renamed, and there
    /// is no word to rewrite.
    #[test]
    fn fp_refuses_a_namespace_variable_rename_beside_a_computed_name() {
        let src = "namespace eval ::ns {\n\
                   \x20   variable v 1\n\
                   \x20   proc p {n} { set $n 2 }\n\
                   }\n";
        let reason = var_hazard(src, "::ns::v")
            .expect("a `set $n` in the same document must refuse the cell rename");
        assert!(reason.contains("computed at run time"), "{reason}");
    }

    /// FN guard: the ordinary namespace-variable document has no dynamic
    /// name and must rename freely.
    #[test]
    fn fn_guard_allows_a_namespace_variable_rename_with_static_names() {
        let src = "namespace eval ::ns {\n\
                   \x20   variable v 1\n\
                   \x20   proc p {} { variable v; return $v }\n\
                   }\n\
                   puts $::ns::v\n";
        assert_eq!(var_hazard(src, "::ns::v"), None);
    }

    // Per-site provenance.  The refusal asks whether *this* word can spell
    // *this* cell, rather than refusing on any dynamic word anywhere in the
    // document.

    /// TN: a dynamic word under a different, statically-written namespace
    /// cannot spell a cell in `::ns`, so the rename proceeds.
    ///
    /// tclsh-proof (8.6.14): `namespace eval ::ns {variable v 1}; namespace
    /// eval ::other {}; set n {::ns::v}; set ::other::$n 99` fails with
    /// `can't set "::other::::ns::v": parent namespace doesn't exist` — the
    /// value lands *under* the written prefix, so no value of `$n` reaches
    /// `::ns::v`.
    #[test]
    fn tn_a_dynamic_name_under_another_namespace_no_longer_refuses() {
        let src = "namespace eval ::ns {\n\
                   \x20   variable v 1\n\
                   }\n\
                   namespace eval ::other {\n\
                   \x20   proc p {n} { set ::other::$n 2 }\n\
                   }\n";
        assert_eq!(
            var_hazard(src, "::ns::v"),
            None,
            "`::other::$n` cannot name `::ns::v`",
        );
    }

    /// TP control for the pair above: the same word *under the renamed
    /// namespace* still refuses — the narrowing is a narrowing, not a
    /// disabling.
    #[test]
    fn tp_a_dynamic_name_under_the_renamed_namespace_still_refuses() {
        let src = "namespace eval ::ns {\n\
                   \x20   variable v 1\n\
                   \x20   proc p {n} { set ::ns::$n 2 }\n\
                   }\n";
        let reason = var_hazard(src, "::ns::v").expect("`::ns::$n` can name the cell");
        assert!(reason.contains("computed at run time"), "{reason}");
    }

    /// TN: a written affix bounds the name too — `${p}_count` can never spell
    /// `v` (tclsh-proof, 8.6.14: `set j 1; set v$j 2` leaves `::ns::total`
    /// untouched and creates only `::v1`).
    #[test]
    fn tn_a_dynamic_name_with_an_unsatisfiable_affix_no_longer_refuses() {
        let src = "namespace eval ::ns {\n\
                   \x20   variable v 1\n\
                   \x20   proc p {pfx} { set ${pfx}_count 2 }\n\
                   }\n";
        assert_eq!(var_hazard(src, "::ns::v"), None);
    }

    /// TP (CRITICAL): the issue's own oracle shape must stay refused — a bare
    /// `$n` is a lone wildcard and really does reach the cell.
    ///
    /// tclsh-proof (8.6.14): `namespace eval ns {variable v 1; proc bump {n}
    /// {variable $n; set $n 2}}; ns::bump v` leaves `set ::ns::v` -> 2.
    #[test]
    fn tp_the_bare_dynamic_name_oracle_still_refuses() {
        let src = "namespace eval ::ns {\n\
                   \x20   variable v 1\n\
                   \x20   proc bump {n} { variable $n; set $n 2 }\n\
                   }\n";
        let reason = var_hazard(src, "::ns::v").expect("`variable $n` really does reach the cell");
        assert!(reason.contains("computed at run time"), "{reason}");
    }

    // Per-site *value* provenance.  The text bound cannot see what a lone
    // `$n` holds; the analyser's dominating-constant lattice can, and carries
    // the answer out on `dynamic_variable_names`.

    /// TN: a `$n` whose dominating constant is provably a different name does
    /// not refuse.
    ///
    /// tclsh-proof (8.6.14): `namespace eval ::ns {variable v 1; proc p {}
    /// {set n other; set $n 2}}; ::ns::p; info exists ::ns::v` -> 1 and
    /// `set ::ns::v` -> 1 — the write landed on `other`, never on `v`.
    #[test]
    fn tn_a_dominating_constant_name_no_longer_refuses() {
        let src = "namespace eval ::ns {\n\
                   \x20   variable v 1\n\
                   \x20   proc p {} { set n other ; set $n 2 }\n\
                   }\n";
        assert_eq!(
            var_hazard(src, "::ns::v"),
            None,
            "`$n` is provably `other` at that site",
        );
    }

    /// TP control: the same shape whose constant **is** the cell's tail still
    /// refuses — the provenance narrows, it does not disable.
    #[test]
    fn tp_a_dominating_constant_naming_the_cell_still_refuses() {
        let src = "namespace eval ::ns {\n\
                   \x20   variable v 1\n\
                   \x20   proc p {} { set n v ; set $n 2 }\n\
                   }\n";
        let reason = var_hazard(src, "::ns::v").expect("`$n` is provably `v` at that site");
        assert!(reason.contains("computed at run time"), "{reason}");
    }

    /// TP: a **branch-dependent** binding dominates nothing, so the site
    /// resolves to `None` and the refusal stands.
    ///
    /// tclsh-proof (8.6.14): `namespace eval ::ns {variable v 1; proc p {c}
    /// {set n other; if {$c} {set n v}; variable v; set $n 2}}; ::ns::p 1`
    /// leaves `set ::ns::v` -> 2 — the conditional branch really does reach
    /// the cell.
    #[test]
    fn tp_a_branch_dependent_constant_still_refuses() {
        let src = "namespace eval ::ns {\n\
                   \x20   variable v 1\n\
                   \x20   proc p {c} { set n other ; if {$c} { set n v } ; variable v ; set $n 2 }\n\
                   }\n";
        let reason = var_hazard(src, "::ns::v").expect("a branch-dependent value proves nothing");
        assert!(reason.contains("computed at run time"), "{reason}");
    }

    /// TP: a parameter-fed name proves nothing either — the caller chooses it.
    #[test]
    fn tp_a_parameter_fed_name_still_refuses() {
        let src = "namespace eval ::ns {\n\
                   \x20   variable v 1\n\
                   \x20   proc p {n} { set $n 2 }\n\
                   }\n";
        let reason = var_hazard(src, "::ns::v").expect("a parameter proves nothing");
        assert!(reason.contains("computed at run time"), "{reason}");
    }

    /// TP: a constant a later write replaced proves nothing — `append`
    /// extends `::ns::` to the cell's own name, and a loop over a computed
    /// list rebinds the name to a value the lattice does not track.
    ///
    /// tclsh-proof (8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0): in `::ns` with
    /// `variable v 1`, `proc p {} {set n ::ns:: ; append n v ; set $n 2}`
    /// leaves `set ::ns::v` -> 2, and `proc q {} {foreach n [list ::ns::v] {}
    /// ; set $n 3}` -> 3.
    #[test]
    fn tp_a_constant_a_later_write_replaced_still_refuses() {
        for body in [
            "set n ::ns:: ; append n v ; set $n 2",
            "set n other ; foreach n [list ::ns::v] {} ; set $n 3",
        ] {
            let src = format!(
                "namespace eval ::ns {{\n    variable v 1\n    proc p {{}} {{ {body} }}\n}}\n"
            );
            let reason = var_hazard(&src, "::ns::v")
                .unwrap_or_else(|| panic!("`$n` can name the cell after `{body}`"));
            assert!(reason.contains("computed at run time"), "{reason}");
        }
    }

    /// Issue #2259 TP: a computed `upvar` / `namespace upvar` otherVar can link
    /// the very cell being renamed, and there is no word to rewrite.
    ///
    /// tclsh-proof (8.6.18 / 9.0.5): after `namespace eval ::ns {variable
    /// version 1}`, `proc p {v} {upvar #0 $v local; return $local}; p
    /// ::ns::version` -> 1, as do the `upvar 1` spelling and `namespace upvar
    /// ::ns $v local` with `p version`.
    #[test]
    fn tp_a_computed_upvar_other_var_refuses() {
        for link in [
            "namespace upvar ::ns $v local",
            "upvar #0 $v local",
            "upvar 1 $v local",
        ] {
            let src = format!(
                "namespace eval ::ns {{ variable version 1 }}\n\
                 proc p {{v}} {{ {link} ; return $local }}\n"
            );
            let reason = var_hazard(&src, "::ns::version")
                .unwrap_or_else(|| panic!("`{link}` can link ::ns::version"));
            assert!(reason.contains("computed at run time"), "{link}: {reason}");
        }
    }

    /// Issue #2259 TN: a literal otherVar is no computed name, and a computed
    /// one whose dominating constant is another name cannot reach this cell.
    ///
    /// tclsh-proof (8.6.18 / 9.0.5): `proc t {} {set n other; upvar #0 $n
    /// local; set local 7}; t` sets `::other` to 7, never `::ns::version`.
    #[test]
    fn tn_a_literal_or_proven_upvar_other_var_does_not_refuse() {
        for link in [
            "namespace upvar ::ns version local",
            "set n other ; upvar #0 $n local",
        ] {
            let src = format!(
                "namespace eval ::ns {{ variable version 1 }}\n\
                 proc p {{}} {{ {link} ; return $local }}\n"
            );
            assert_eq!(var_hazard(&src, "::ns::version"), None, "{link}");
        }
    }

    /// The provenance table itself: a resolvable site carries its value, an
    /// unresolvable one carries `None`, and a **braced** name word — which
    /// substitutes nothing — is not a dynamic site at all.
    ///
    /// tclsh-proof (8.6.14): `set {$n} v; info exists {$n}` -> 1 while
    /// `info exists n` -> 0.
    #[test]
    fn the_provenance_table_records_each_site_once() {
        let analysis = analyse(
            "proc a {} { set n other ; set $n 2 }\n\
             proc b {p} { set $p 2 }\n\
             proc c {} { set {$n} 2 }\n",
        );
        let resolutions: Vec<Option<&str>> = analysis
            .dynamic_variable_names
            .iter()
            .map(|s| s.resolved.as_deref())
            .collect();
        assert_eq!(
            resolutions,
            [Some("other"), None],
            "one row per computed name word; a braced literal name is not one",
        );
        assert!(
            analysis.dynamic_variable_names.iter().all(|s| s.writes),
            "both sites are `set` targets",
        );
    }

    // A moved member's declaration site is the
    // `renamemethod`'s destination word, so renaming it rewrites that word and
    // some new names produce a body real Tcl refuses to run.  The gate reads
    // the same `RenamedMember` fold the W315 diagnostic does.

    /// TP: `renamemethod old new` + renaming `new` back to `old` would emit
    /// `renamemethod old old`, which fails `cannot rename method to itself`
    /// and creates no class (tclsh 9.0.4 / 8.6.14).
    #[test]
    fn tp_refuses_renaming_a_moved_member_to_its_own_source() {
        let src = "oo::class create C {\n\
                   \x20   method old {} { return 1 }\n\
                   \x20   renamemethod old new\n\
                   }\n";
        let reason = hazard_to(
            src,
            &["::C"],
            "new",
            false,
            "old",
            crate::profile_for_dialect("tcl9.0"),
        )
        .expect("renaming the moved member to its source must refuse");
        assert!(
            reason.contains("cannot rename method to itself"),
            "{reason}"
        );
    }

    /// TP: renaming it onto a **live same-side sibling** would emit
    /// `renamemethod old sib` -> `method called sib already exists`.
    #[test]
    fn tp_refuses_renaming_a_moved_member_onto_a_live_sibling() {
        let src = "oo::class create C {\n\
                   \x20   method old {} { return 1 }\n\
                   \x20   method sib {} { return 2 }\n\
                   \x20   renamemethod old new\n\
                   }\n";
        let reason = hazard_to(
            src,
            &["::C"],
            "new",
            false,
            "sib",
            crate::profile_for_dialect("tcl9.0"),
        )
        .expect("renaming the moved member onto a live sibling must refuse");
        assert!(
            reason.contains("method called sib already exists"),
            "{reason}"
        );
    }

    /// TP, the mirror: renaming the ordinary sibling *into* the destination a
    /// later `renamemethod` needs free collides at that same site.
    #[test]
    fn tp_refuses_renaming_a_sibling_onto_a_later_rename_destination() {
        let src = "oo::class create C {\n\
                   \x20   method old {} { return 1 }\n\
                   \x20   method sib {} { return 2 }\n\
                   \x20   renamemethod old new\n\
                   }\n";
        let reason = hazard_to(
            src,
            &["::C"],
            "sib",
            false,
            "new",
            crate::profile_for_dialect("tcl9.0"),
        )
        .expect("renaming a sibling onto a later rename destination must refuse");
        assert!(
            reason.contains("method called new already exists"),
            "{reason}"
        );
    }

    /// TN: a fresh destination is a legal rename and must not be refused.
    #[test]
    fn tn_allows_renaming_a_moved_member_to_a_fresh_name() {
        let src = "oo::class create C {\n\
                   \x20   method old {} { return 1 }\n\
                   \x20   method sib {} { return 2 }\n\
                   \x20   renamemethod old new\n\
                   }\n";
        assert_eq!(
            hazard_to(
                src,
                &["::C"],
                "new",
                false,
                "fresh",
                crate::profile_for_dialect("tcl9.0")
            ),
            None
        );
    }

    /// TN (CRITICAL): a name live only on the **other** side is not a
    /// collision — `method old {} {…}` + `self { method sib {} {…} }` +
    /// `renamemethod old sib` runs fine on 9.0.4 and 8.6.14.
    #[test]
    fn tn_allows_renaming_a_moved_member_onto_a_cross_side_name() {
        let src = "oo::class create C {\n\
                   \x20   method old {} { return 1 }\n\
                   \x20   self { method sib {} { return 2 } }\n\
                   \x20   renamemethod old new\n\
                   }\n";
        assert_eq!(
            hazard_to(
                src,
                &["::C"],
                "new",
                false,
                "sib",
                crate::profile_for_dialect("tcl9.0")
            ),
            None
        );
    }

    /// TN: a destination deleted *before* the move is free — the snapshot is
    /// taken at the move's own point in the body, exactly as Tcl reads it.
    #[test]
    fn tn_allows_renaming_a_moved_member_onto_an_earlier_deleted_name() {
        let src = "oo::class create C {\n\
                   \x20   method old {} { return 1 }\n\
                   \x20   method sib {} { return 2 }\n\
                   \x20   deletemethod sib\n\
                   \x20   renamemethod old new\n\
                   }\n";
        assert_eq!(
            hazard_to(
                src,
                &["::C"],
                "new",
                false,
                "sib",
                crate::profile_for_dialect("tcl9.0")
            ),
            None
        );
    }

    /// TN (CRITICAL): the hazard is **side-local**. An
    /// instance-side `renamemethod old same` says nothing about a
    /// class-object-side `same`, so renaming that class-side member to `old` is
    /// legal and must not be refused. Oracle, byte-identical on tclsh 9.0.4 and
    /// 8.6.14 — the post-edit body creates the class and both members dispatch:
    ///
    /// ```tcl
    /// oo::class create ::P2 { method old {} { return inst-old }
    ///                         renamemethod old same
    ///                         self { method old {} { return cls-old } } }
    /// info class methods ::P2   ;# -> same        [::P2 new] same -> inst-old
    /// info object methods ::P2  ;# -> old         ::P2 old        -> cls-old
    /// ```
    #[test]
    fn tn_an_instance_side_move_does_not_gate_a_class_side_rename() {
        let src = "oo::class create C {\n\
                   \x20   method old {} { return 1 }\n\
                   \x20   renamemethod old same\n\
                   \x20   self { method same {} { return 2 } }\n\
                   }\n";
        assert_eq!(
            hazard_to(
                src,
                &["::C"],
                "same",
                true,
                "old",
                crate::profile_for_dialect("tcl9.0")
            ),
            None,
            "an instance-side move must not refuse a class-side rename",
        );
    }

    /// TN, the mirror: a class-object-side move says nothing about an
    /// instance-side member of the same name.
    #[test]
    fn tn_a_class_side_move_does_not_gate_an_instance_side_rename() {
        let src = "oo::class create C {\n\
                   \x20   self { method old {} { return 1 }\n\
                   \x20          renamemethod old same }\n\
                   \x20   method same {} { return 2 }\n\
                   }\n";
        assert_eq!(
            hazard_to(
                src,
                &["::C"],
                "same",
                false,
                "old",
                crate::profile_for_dialect("tcl9.0")
            ),
            None,
            "a class-side move must not refuse an instance-side rename",
        );
    }

    /// TP control for the pair above: on the **same** side the refusal still
    /// fires, so the side filter narrowed the arm rather than disabling it.
    #[test]
    fn tp_the_side_filter_keeps_the_same_side_refusal() {
        let src = "oo::class create C {\n\
                   \x20   self { method old {} { return 1 }\n\
                   \x20          renamemethod old same }\n\
                   }\n";
        let reason = hazard_to(
            src,
            &["::C"],
            "same",
            true,
            "old",
            crate::profile_for_dialect("tcl9.0"),
        )
        .expect("a class-side move must still gate a class-side rename");
        assert!(
            reason.contains("cannot rename method to itself"),
            "{reason}"
        );
    }

    /// TN: the mirror arm is side-local too — an instance-side sibling renamed
    /// into a *class-side* move's destination collides with nothing.
    #[test]
    fn tn_the_mirror_arm_is_side_local() {
        let src = "oo::class create C {\n\
                   \x20   self { method old {} { return 1 }\n\
                   \x20          method sib {} { return 2 }\n\
                   \x20          renamemethod old new }\n\
                   \x20   method sib {} { return 3 }\n\
                   }\n";
        assert_eq!(
            hazard_to(
                src,
                &["::C"],
                "sib",
                false,
                "new",
                crate::profile_for_dialect("tcl9.0")
            ),
            None,
            "an instance-side `sib` is not the class-side move's blocker",
        );
    }

    /// TN: a class with no `renamemethod` at all is untouched by the new arm.
    #[test]
    fn tn_allows_an_ordinary_member_rename_with_no_renamemethod_in_the_body() {
        let src = "oo::class create C {\n\
                   \x20   method old {} { return 1 }\n\
                   \x20   method sib {} { return 2 }\n\
                   }\n";
        assert_eq!(
            hazard_to(
                src,
                &["::C"],
                "old",
                false,
                "sib",
                crate::profile_for_dialect("tcl9.0")
            ),
            None
        );
    }
}
