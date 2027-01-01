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

//! Dynamic-name barrier facts.
//!
//! Name-level SSA and the def-use chains built on it answer questions of the
//! form "is `x` defined here?" and "is this store to `x` ever read?".  Both
//! are only answerable while every variable access in the function spells its
//! target out.  Tcl lets a program compute the name instead:
//!
//! ```tcl
//! set $switch {}          ;# writes whatever variable $switch names
//! lappend out [set $name] ;# reads whatever variable $name names
//! ```
//!
//! After a **dynamic write**, *any* name may be defined, so "`x` was never
//! defined here" is no longer provable.  After a **dynamic read**, *any*
//! store may have been observed, so "this store is never read" is no longer
//! provable.  After a **dynamic destroy** (`unset $n`), *any* name may have
//! ceased to exist, so even "this parameter certainly exists" is no longer
//! provable.
//!
//! The three facts are deliberately **flags, not name sets**: a dynamic
//! access clobbers the whole name space, so enumerating candidates would be
//! both unsound (the value can come from anywhere) and unbounded.  Three
//! bools is the whole lattice, computed in one flow-insensitive walk, so the
//! consumers pay `O(1)` per query.
//!
//! Which argument of which command names a variable is **the registry's**
//! answer ([`ArgRole::VarWrite`] / [`ArgRole::VarRead`] /
//! [`Traits::DESTROYS_VARIABLE`] / [`Traits::PERFORMS_SUBSTITUTION`]) — this
//! module holds no command names.
//!
//! A loop's or a handler's variable list ([`ArgRole::LoopVarList`]) that
//! substitutes writes a computed name, and an alias of a computed name in this
//! frame stands for any of its variables; a diagnostic counts it only where
//! something writes through it ([`crate::computed_links`]). A lowered loop keeps only the names
//! it could read, so its iterators say when the word was computed and the CFG
//! records where ([`CfgFunction::computed_binders`]). The commands a nested
//! script runs in this frame (`[catch {set $n}]`) are walked like the
//! statement's own.
//!
//! # Soundness direction
//!
//! Every consumer abstains when its fact is set: warnings go silent
//! (`W210` / `W211` / `W220` / `I230`) and the optimiser declines to fold or
//! eliminate (`O101` / `O109` / `O126`).  Both are the same direction — say
//! less rather than say something wrong.
//!
//! # Caller-frame injection
//!
//! A second, independent way to lose the name space is to have somebody
//! *else* write it.  Tcl's frame-crossing commands make a callee's writes
//! land in the caller's frame, and the caller's own text shows nothing:
//!
//! ```tcl
//! proc runner {body} { uplevel 1 $body }   ;# runs $body in the CALLER's frame
//! proc f {s} { runner $s; puts $x }        ;# $x may well be set — by $s
//! ```
//!
//! Which frame each such command targets is registry data
//! ([`FrameEffectSpec`]), and the answer decides who goes blind:
//!
//! | shape | frame written | recorded by |
//! |---|---|---|
//! | `eval $body` | the frame it is written in | this module, directly |
//! | `argparse {…}` | the frame that *called* it | this module, directly |
//! | a stub's `-frame caller` | the frame that *called* it | this module, from [`CfgFunction::declared_frame_effects`] |
//! | `uplevel 1 $body` in a proc | that proc's caller | the proc's [frame-effect summary][sum], read at each call site |
//! | `upvar 1 $computed x` | that proc's caller | the same summary |
//!
//! The first three are visible in the function's own statements, so the walk
//! below raises the flags itself: a command the document declares as a plain
//! call brings the frame effect its declaration states where the catalogue
//! holds no command of that name ([`crate::ir::DeclaredFrameEffects`]), which
//! the CFG builder records on the function for this walk.  The last two are visible only with the
//! module-wide proc summaries, which the CFG builder holds and this
//! per-function walk does not — so it records them on
//! [`CfgFunction::caller_frame_barrier`], and
//! [`dynamic_name_barrier`] folds them in.  Either way the fact lands in
//! the same three bits, so every consumer's abstention rule is unchanged
//! and the cost stays `O(1)` per query.
//!
//! The function's flags are the flow-insensitive union, which every
//! whole-function consumer (`W210` / `W211` / `W220`, `O109` / `O126`)
//! reads once and abstains on. The one flow-sensitive consumer, the
//! existence rung, reads each statement's own flags
//! ([`statement_barrier`], [`terminator_barrier`]) and applies them from
//! that statement on, so a computed name after a `[info exists …]` test no
//! longer blinds the test.
//!
//! `uplevel 1 $body` written *inside* a proc raises nothing for that proc:
//! the script runs one frame **up**, so the proc's own locals are
//! untouched. tclsh 9.0.4 / 8.6.14, identical: `proc runner {body} {set
//! helper 42; uplevel 1 $body}` invoked with `{set x $helper}` raises
//! `can't read "helper": no such variable`, while the same body under
//! `eval $body` reads `42`.
//!
//! [sum]: crate::cfg_builder::upvar_info::UpvarInfo
//!
//! A **computed command head** (`$cmd length foo`, `[pick] $n 1`) is the same
//! case one level up: the *command* is run-time data, so no argument of it has
//! a knowable role, and the walk skips the call entirely.
//!
//! Skipping is load-bearing, not just imprecise-but-harmless.  A head word's
//! text is its lexical *content*, so `$set` reads back as `set` and `[pick]`
//! as `pick`; resolving that against the registry answers for a command that
//! never runs.  `proc f {set} {if {[$set length foo]} {puts $length}}` really
//! executes `string length foo` when called as `f string`, defining nothing
//! (tclsh 9.0.4 / 8.6.14 both error `can't read "length": no such variable`).
//!
//! Such a call deliberately raises **no** flag either, rather than all three:
//!
//! - This module answers one question — *was a **known** command handed a
//!   computed name?*  "Could an unknown command do anything?" is a different,
//!   much larger question — the same one that puts `eval` / `uplevel` out of
//!   scope above.
//! - Unknown-command blindness already has an owner.  A `$cmd …` statement
//!   lowers to [`Statement::Barrier`], which the existence rung already
//!   treats as touching every place, before it consults these flags at all.
//! - Raising a flag would be wildly over-broad: `$obj method`, `$cmd arg`, and
//!   every `TclOO` dispatch would silence `W210` / `W211` / `W220` / `I230`
//!   and switch off `O101` / `O109` / `O126` for the whole function.  An
//!   over-broad fact kills real diagnostics just as surely as a wrong one
//!   invents false positives.

use std::cell::RefCell;
use std::collections::BTreeSet;

use tcl_lexer::{
    LexerConfig, Span, backslash_escape_end_in, backslash_subst_in, command_substitution_end,
    var_ref_extent,
};
use tcl_registry::frame_effect::{FrameArgLayout, FrameEffectSpec, FrameLevel};
use tcl_registry::hooks::AnalyserHookId;
use tcl_registry::{ArgRole, CommandRegistry, Traits};
use tcl_syntax::naming::split_written_element_ref;

use crate::cfg::{Function as CfgFunction, Terminator};
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::expr_ast::ExprNode;
use crate::ir::{DeclaredFrameEffects, Statement};

/// Whether a function accesses variables whose *name* is computed at run
/// time, split by the direction each blinds.
///
/// See the [module docs](self) for the lattice and the soundness direction
/// each flag imposes on its consumers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DynamicNameBarrier {
    /// A command creates or overwrites a variable whose name is computed at
    /// run time (`set $var v`, `lappend $n 1`, `array set $a {…}`).  After
    /// it, **any** name may be defined.
    pub writes: bool,
    /// A command destroys a variable whose name is computed at run time
    /// (`unset $n`).  After it, **any** name may have ceased to exist.
    pub destroys: bool,
    /// A command reads a variable whose name is computed at run time
    /// (`set $v`, `parray $a`, `incr $n`, `subst $tmpl`).  After it, **any** store may
    /// have been observed.
    pub reads: bool,
}

impl DynamicNameBarrier {
    /// True when no direction is blinded — the function names every variable
    /// it touches.
    #[must_use]
    pub const fn is_clear(self) -> bool {
        !self.writes && !self.destroys && !self.reads
    }

    /// Union with `other` — the lattice join.  Blindness only accumulates,
    /// so merging two sources of it (this walk and the CFG builder's
    /// caller-frame record) is a per-flag `or`.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self {
            writes: self.writes || other.writes,
            destroys: self.destroys || other.destroys,
            reads: self.reads || other.reads,
        }
    }

    /// Every direction blinded — an arbitrary script ran in this frame, so
    /// any name may have been created, read, or destroyed.
    pub const OPAQUE_SCRIPT: Self = Self {
        writes: true,
        destroys: true,
        reads: true,
    };
}

/// Whether *word* — an argument sitting in a registry-declared
/// variable-name role — names a variable the compiler cannot resolve
/// statically.
///
/// `word` arrives either as the segmenter's *reconstructed* text, in which a
/// `$name` substitution is canonicalised to its braced spelling `${name}`, or
/// as a token's verbatim `$name` spelling.  Both mean the same thing —
/// `${name}` really is a substitution in Tcl, not a literal name (tclsh
/// 9.0.4 / 8.6.14: `set x foo; set ${x} bar; info exists foo` → `1`) — so any
/// `$` or `[` in the *name position* means the name comes from run-time data.
///
/// The caller must first rule out a **brace-quoted** word: `{$n}` carries the
/// same `$` but substitutes nothing, and this function cannot tell the two
/// spellings apart on text alone.  [`scan_command`] applies that check.
///
/// Three shapes are deliberately **not** dynamic:
///
/// - `a($k)` — a run-time-chosen *element* of the statically named array
///   `a`. The [place model](crate::place) already tracks element identity;
///   treating it as a whole-name clobber would silence array diagnostics
///   wholesale. A name that does not end in `)` is no element, so
///   `a(b)c$k` is a computed scalar name, and `a\($k)`, whose `(` is
///   escaped, is an element only once the word is built.
/// - `${ns}::tail` — a `::`-qualified name binds or targets its **tail**, so
///   a computed *namespace* leaves the name itself known.  `variable
///   ${name}::graphAttr` creates the local `graphAttr` whatever `$name`
///   holds (tclsh 9.0.4 / 8.6.14), and cannot conjure any other local.
/// - the empty word — `set {} 1` names the (literal) empty-named variable.
#[must_use]
pub fn names_a_dynamic_variable(word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    let base = split_written_element_ref(word).map_or(word, |(base, _)| base);
    let tail = base.rsplit("::").next().unwrap_or(base);
    tail.contains('$') || tail.contains('[')
}

/// Whether the variable-name word `word` — one
/// [`names_a_dynamic_variable`] has already classified dynamic — **can spell**
/// the fully-qualified cell `qualified_cell`.
///
/// The per-site provenance question the rename gate needs: "any dynamic
/// variable word in the document" is a far blunter refusal than the language
/// requires, because a word's *written* text already bounds the set of names
/// it can produce.  A substitution can evaluate to anything, but the literal
/// characters around it cannot change — so the word is a pattern, its
/// substitutions are wildcards, and a cell no spelling of which matches that
/// pattern is provably out of reach.
///
/// The pattern is matched against every way the cell can be *written* at a
/// use site: the rooted name and each of its `::`-segment suffixes
/// (`::ns::v` → `::ns::v`, `ns::v`, `v`), which covers the absolute spelling
/// and every relative one.  A wildcard matches the empty string too — an
/// empty substitution really does collapse (tclsh-proof, 8.6.14: `set i {};
/// set v$i 1` leaves `info exists v` -> 1).
///
/// Abstain-toward-refuse stays the rule: `true` (could spell it) is the
/// answer for anything unproven, including a bare `$n`, which is a lone
/// wildcard and matches every spelling.
///
/// tclsh-proof (8.6.14) for the two facts the bound rests on:
///
/// ```text
/// namespace eval ::ns { variable v 1 } ; namespace eval ::other {}
/// set n {::ns::v} ; set ::other::$n 99
///   -> can't set "::other::::ns::v": parent namespace doesn't exist
/// ;# a written prefix confines the name — a substitution cannot escape it
/// namespace eval ::ns { variable total 5 } ; set j 1 ; set v$j 2
///   -> info vars ::v* is {::v1}, ::ns::total still 5
/// ```
/// `config` is the **document's** lexer view (its `${…}` close rule and bare
/// name grammar), and it is a required parameter rather than a defaulted one
/// on purpose. Where the closer lands
/// decides how much of the word is *literal*, and the literal characters are
/// the whole bound this gate rests on, so the two release rules move the
/// answer in opposite directions:
///
/// - Reading an **8.x** document with the 9.x rule makes `${a{b}c}` one
///   wildcard, which matches every cell — so a rename that is provably safe is
///   refused (the LSP declines an otherwise-fine namespace/variable rename).
/// - Reading a **9.x** document with the 8.x rule makes it a wildcard followed
///   by the literal `c}` — a narrower pattern, so a cell the word really can
///   spell is judged out of reach and the rename proceeds *unsafely*.
///
/// There is deliberately no overload defaulting to
/// [`tcl_lexer::LexerConfig::default`]: every production caller
/// (`tcl_lsp_core::rename_safety`, `tcl_lsp_core::namespace_rename`) holds a
/// resolved `DialectProfile`, and silently taking the default is the defect
/// this parameter exists to prevent.
#[must_use]
pub fn dynamic_variable_word_can_spell(
    word: &str,
    qualified_cell: &str,
    config: LexerConfig,
) -> bool {
    // An element suffix names an element of the base array, so the *variable*
    // this word names is the base — the same split `names_a_dynamic_variable`
    // makes.
    let base = word.split_once('(').map_or(word, |(base, _)| base);
    let pattern = name_word_pattern(base, config);
    cell_spellings(qualified_cell).any(|spelling| pattern_matches(&pattern, spelling))
}

/// One piece of a variable-name word: a run of literal characters, or a
/// substitution whose value is unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
enum NamePiece {
    Literal(String),
    /// `$name`, `${name}`, or `[cmd …]` — any string, the empty one included.
    Wildcard,
}

/// Split a variable-name word into its literal runs and its substitutions.
///
/// Text arrives either as the segmenter's reconstructed form (a `$name`
/// substitution canonicalised to `${name}`) or as a token's verbatim
/// spelling, so both are recognised — the same double spelling
/// [`names_a_dynamic_variable`] documents.
fn name_word_pattern(word: &str, config: LexerConfig) -> Vec<NamePiece> {
    let bytes = word.as_bytes();
    let mut pieces: Vec<NamePiece> = Vec::new();
    let mut literal = String::new();
    let mut i = 0usize;
    let push_wildcard = |pieces: &mut Vec<NamePiece>, literal: &mut String| {
        if !literal.is_empty() {
            pieces.push(NamePiece::Literal(std::mem::take(literal)));
        }
        if pieces.last() != Some(&NamePiece::Wildcard) {
            pieces.push(NamePiece::Wildcard);
        }
    };
    while i < bytes.len() {
        match bytes[i] {
            b'$' if let Some(extent) = tcl_lexer::var_ref_extent(bytes, i, config) => {
                // An unterminated `${` has no closer, so the wildcard runs to
                // the end of the word — which is what a lenient tokeniser
                // does with it. A `$` naming nothing is literal text.
                i = extent.end;
                push_wildcard(&mut pieces, &mut literal);
            }
            b'[' => {
                let mut depth = 0usize;
                while i < bytes.len() {
                    match bytes[i] {
                        b'[' => depth += 1,
                        b']' => {
                            depth -= 1;
                            if depth == 0 {
                                i += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    i += 1;
                }
                push_wildcard(&mut pieces, &mut literal);
            }
            _ => {
                let ch_len = word[i..].chars().next().map_or(1, char::len_utf8);
                literal.push_str(&word[i..i + ch_len]);
                i += ch_len;
            }
        }
    }
    if !literal.is_empty() {
        pieces.push(NamePiece::Literal(literal));
    }
    pieces
}

/// Every way `qualified_cell` can be written at a use site: the rooted name
/// and each of its `::`-segment suffixes.
///
/// `::ns::v` yields `::ns::v`, `ns::v`, `v` — the absolute spelling plus the
/// relative ones a site inside an enclosing namespace would use.  Over-wide
/// on purpose: a spelling that could not actually resolve to this cell from
/// some site only ever adds a refusal, never removes one.
fn cell_spellings(qualified_cell: &str) -> impl Iterator<Item = &str> {
    let rooted = qualified_cell.starts_with("::");
    let bare = qualified_cell.trim_start_matches("::");
    std::iter::once(qualified_cell)
        .chain(std::iter::once(bare).filter(move |_| rooted))
        .chain(bare.match_indices("::").map(|(at, _)| &bare[at + 2..]))
}

/// Wildcard match — `NamePiece::Wildcard` is `*`, literals must appear in
/// order.  The classic greedy scan: each literal is found at or after the
/// current position, anchored when it is the first / last piece.
fn pattern_matches(pattern: &[NamePiece], candidate: &str) -> bool {
    let mut rest = candidate;
    let mut free = false;
    for (idx, piece) in pattern.iter().enumerate() {
        match piece {
            NamePiece::Wildcard => free = true,
            NamePiece::Literal(lit) => {
                let at = if free {
                    match rest.find(lit.as_str()) {
                        Some(at) => at,
                        None => return false,
                    }
                } else if rest.starts_with(lit.as_str()) {
                    0
                } else {
                    return false;
                };
                // The final literal must reach the end of the candidate.
                if idx + 1 == pattern.len() {
                    return if free {
                        rest.ends_with(lit.as_str())
                    } else {
                        rest == lit.as_str()
                    };
                }
                rest = &rest[at + lit.len()..];
                free = false;
            }
        }
    }
    // Ended on a wildcard (or an empty pattern): the remainder is free only
    // when a wildcard can absorb it.
    free || rest.is_empty()
}

/// The lexer config a **profile-built** registry implies — the dialect
/// [`dynamic_name_barrier`] must split its `[…]` texts under.
///
/// `registry_for_dialect` / `registry_for_profile` stamp the dialect profile
/// on the registry, and that profile's `grammar` is the very field
/// [`LexerConfig::for_profile`] reads, so the two cannot drift.  A
/// hand-assembled registry carries no profile and answers the default
/// (Tcl-8.5+) config, which is what a caller with no dialect view had anyway.
/// A caller that already holds the document's own config (the compile
/// pipeline's [`crate::compilation_unit::UnitBuildOptions::config`]) should
/// pass that instead.
#[must_use]
pub fn lexer_config_for(registry: &CommandRegistry) -> LexerConfig {
    LexerConfig::for_profile(registry.profile())
}

/// Compute the [`DynamicNameBarrier`] for `cfg`.
///
/// One flow-insensitive walk over every statement, terminator condition, and
/// nested `[…]` command substitution in the function.  Flow-insensitivity is
/// the conservative choice: a read *before* the dynamic write is blinded too,
/// which only ever silences, never invents, a fact.
///
/// `config` is the **document's** lexer config, and it is load-bearing rather
/// than cosmetic: the `[…]` texts this walk re-splits must break into words
/// the same way the IR did, or the two disagree about which argument sits in a
/// variable-name role.  Under `f5-irules` the segmenter splits `cmd {a}{b}`
/// into three words and a Tcl-configured split into two; under `tcl8.4` a
/// `{*}` is a literal word rather than an expansion marker.  A boundary
/// disagreement can drop a dynamic write off the name-role index, leaving the
/// barrier clear and letting SCCP propagate a constant across it.
/// Build it from the same dialect the lowering used —
/// [`lexer_config_for`] does that from a profile-built registry.
#[must_use]
pub fn dynamic_name_barrier(
    cfg: &CfgFunction,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> DynamicNameBarrier {
    dynamic_name_barrier_from(cfg, cfg.caller_frame_barrier, registry, config)
}

/// [`dynamic_name_barrier`] joined onto `caller_frame` instead of the CFG's
/// full [`CfgFunction::caller_frame_barrier`] — for a consumer that reads
/// [`CfgFunction::caller_frame_barrier_except_computed_heads`].
#[must_use]
pub fn dynamic_name_barrier_from(
    cfg: &CfgFunction,
    caller_frame: DynamicNameBarrier,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> DynamicNameBarrier {
    // Caller-frame injection the CFG builder already resolved against the
    // module-wide proc summaries — the same three bits, joined in.
    let mut barrier = caller_frame;
    let commands = Commands::in_cfg(cfg, registry);
    for block in cfg.blocks.values() {
        for stmt in &block.statements {
            barrier = barrier.union(cfg_statement_barrier(stmt, cfg, commands, config));
        }
        if let Some(terminator) = &block.terminator {
            barrier = barrier.union(scan_terminator(terminator, commands, config));
        }
    }
    barrier
}

/// Where `cfg`'s own commands write a computed name when neither an alias of one
/// nor a script that spells its commands is counted as such a write, a
/// terminator being `usize::MAX`, and the locals of those aliases. An alias
/// whose local is computed too still counts.
pub(crate) fn writes_beside_links(
    cfg: &CfgFunction,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> (Vec<(crate::cfg::BlockId, usize)>, BTreeSet<String>) {
    let links = RefCell::new(BTreeSet::new());
    let commands = |span: Option<Span>| Commands {
        links: Some(&links),
        spelled_scripts: span.is_some_and(|span| cfg.spelled_scripts.contains(&span)),
        ..Commands::in_cfg(cfg, registry)
    };
    let mut writes = Vec::new();
    for (&id, block) in &cfg.blocks {
        for (index, stmt) in block.statements.iter().enumerate() {
            let own = commands(Some(stmt.span()));
            if cfg_statement_barrier(stmt, cfg, own, config).writes {
                writes.push((id, index));
            }
        }
        let end = block.terminator.as_ref();
        if end.is_some_and(|end| scan_terminator(end, commands(end.span()), config).writes) {
            writes.push((id, usize::MAX));
        }
    }
    (writes, links.into_inner())
}

/// The computed-name facts one statement raises, its `[…]` substitutions
/// and nested bodies included: the per-statement half of
/// [`dynamic_name_barrier`], for the one consumer that applies a computed
/// name from the statement that performs it on — the existence rung
/// (`docs/design/compiler/value-transfers.md` § *Existence*), where a
/// dynamic write turns every unbound place may-bound from that statement
/// on, and a dynamic destroy every bound one. `declared` is the function's
/// [`CfgFunction::declared_frame_effects`].
#[must_use]
pub fn statement_barrier(
    stmt: &Statement,
    registry: &CommandRegistry,
    declared: &DeclaredFrameEffects,
    config: LexerConfig,
) -> DynamicNameBarrier {
    let commands = Commands {
        registry,
        declared,
        global_frame: false,
        links: None,
        spelled_scripts: false,
    };
    scan_statement_barrier(stmt, commands, config, true)
}

/// [`statement_barrier`] of the statement's own words, without the scripts
/// nested in it.
pub(crate) fn own_statement_barrier(
    stmt: &Statement,
    registry: &CommandRegistry,
    declared: &DeclaredFrameEffects,
    config: LexerConfig,
) -> DynamicNameBarrier {
    let mut barrier = DynamicNameBarrier::default();
    let commands = Commands {
        registry,
        declared,
        global_frame: false,
        links: None,
        spelled_scripts: false,
    };
    scan_statement(stmt, commands, &mut barrier, config, true);
    barrier
}

/// The statement's computed names, with the CFG's retained-procedure
/// dispatch proof. The actual argument words still substitute normally.
pub(crate) fn statement_barrier_in_cfg(
    stmt: &Statement,
    cfg: &CfgFunction,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> DynamicNameBarrier {
    cfg_statement_barrier(stmt, cfg, Commands::in_cfg(cfg, registry), config)
}

fn cfg_statement_barrier(
    stmt: &Statement,
    cfg: &CfgFunction,
    commands: Commands<'_>,
    config: LexerConfig,
) -> DynamicNameBarrier {
    let dispatches_to_procedure = matches!(stmt, Statement::Call { command, .. }
        if cfg.procedure_calls.get(command).is_some_and(Option::is_some));
    let mut barrier = scan_statement_barrier(stmt, commands, config, !dispatches_to_procedure);
    if let Some(binders) = cfg.computed_binders.get(&stmt.span()) {
        barrier = barrier.union(*binders);
    }
    barrier
}

/// What the words of a loop or a `try` may do through a computed name, its
/// variable lists' own writes included.
pub(crate) fn binder_words_barrier(
    stmt: &Statement,
    commands: Commands<'_>,
    config: LexerConfig,
) -> DynamicNameBarrier {
    let mut barrier = DynamicNameBarrier {
        writes: binds_a_computed_list(stmt),
        ..DynamicNameBarrier::default()
    };
    let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, commands.registry);
    scan_commands(&embedded, commands, &mut barrier, config);
    barrier
}

/// Whether a word that names the variables `stmt`, a loop, a `try` or a
/// `catch`, binds substitutes.
pub(crate) fn binds_a_computed_list(stmt: &Statement) -> bool {
    match stmt {
        Statement::Foreach { iterators, .. } => {
            iterators.iter().any(|group| group.vars_word.is_some())
        }
        Statement::Try { handlers, .. } => {
            handlers.iter().any(|handler| handler.vars_word.is_some())
        }
        Statement::Catch {
            raw_args, tokens, ..
        } => raw_args.iter().enumerate().skip(1).any(|(index, word)| {
            word.contains(['$', '['])
                && !tokens
                    .as_ref()
                    .is_some_and(|tokens| tokens.arg_is_braced_literal(index))
        }),
        _ => false,
    }
}

fn scan_statement_barrier(
    stmt: &Statement,
    commands: Commands<'_>,
    config: LexerConfig,
    direct_roles: bool,
) -> DynamicNameBarrier {
    let mut barrier = DynamicNameBarrier::default();
    scan_statement(stmt, commands, &mut barrier, config, direct_roles);
    // The CFG builder flattens structured control flow, but a non-lowered
    // (glob / regexp / fall-through) `switch` keeps its arm bodies inline;
    // descend through whatever nests.
    for script in crate::ir_helpers::nested_bodies(stmt) {
        crate::ir::for_each_statement(script, &mut |inner| {
            scan_statement(inner, commands, &mut barrier, config, true);
        });
    }
    barrier
}

/// The computed-name facts a block's terminator raises: a branch
/// condition's substitutions, or a returned word's — `return [set $n]`
/// lowers to a terminator, not a statement.
#[must_use]
pub fn terminator_barrier(
    terminator: &Terminator,
    cfg: &CfgFunction,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> DynamicNameBarrier {
    scan_terminator(terminator, Commands::in_cfg(cfg, registry), config)
}

fn scan_terminator(
    terminator: &Terminator,
    commands: Commands<'_>,
    config: LexerConfig,
) -> DynamicNameBarrier {
    let mut barrier = DynamicNameBarrier::default();
    let (value, expr) = match terminator {
        Terminator::Branch { condition, .. } => (None, Some(condition)),
        Terminator::Return { value, expr, .. } => (value.as_ref(), expr.as_ref()),
        Terminator::Goto { .. } => (None, None),
    };
    if let Some(value) = value {
        scan_text(value, commands, &mut barrier, 0, config);
        let embedded = crate::ir_helpers::text_command_substitutions(value, commands.registry);
        scan_commands(&embedded, commands, &mut barrier, config);
    }
    if let Some(expr) = expr {
        scan_expr(expr, commands, &mut barrier, config);
        let embedded =
            crate::ir_helpers::expression_command_substitutions(expr, commands.registry, None);
        scan_commands(&embedded, commands, &mut barrier, config);
    }
    barrier
}

/// The commands a scan reads the frame effect and the name roles of: the
/// catalogue, and the commands the document declares as plain calls, whose
/// frame effect the declaration states ([`DeclaredFrameEffects`]).
#[derive(Clone, Copy)]
pub(crate) struct Commands<'a> {
    pub registry: &'a CommandRegistry,
    pub declared: &'a DeclaredFrameEffects,
    /// Whether the code runs in the global frame, which `#0` then names.
    pub global_frame: bool,
    /// Where the local of an alias of a computed name goes when the alias
    /// is not itself a write ([`writes_beside_links`]).
    pub links: Option<&'a RefCell<BTreeSet<String>>>,
    /// Whether a script the code runs in this frame spells its commands
    /// ([`CfgFunction::spelled_scripts`]).
    pub spelled_scripts: bool,
}

/// The word an alias spells its local with.
#[derive(Clone, Copy)]
struct LinkLocal<'a> {
    word: Option<&'a str>,
    braced: bool,
}

impl<'a> Commands<'a> {
    fn in_cfg(cfg: &'a CfgFunction, registry: &'a CommandRegistry) -> Self {
        Self {
            registry,
            declared: &cfg.declared_frame_effects,
            global_frame: cfg.top_level,
            links: None,
            spelled_scripts: false,
        }
    }

    /// What binding `local` to `source`, a computed name in this frame, does.
    fn link_barrier(
        self,
        source: &str,
        local: LinkLocal<'_>,
        config: LexerConfig,
    ) -> DynamicNameBarrier {
        let mut barrier = DynamicNameBarrier::OPAQUE_SCRIPT;
        if let Some(links) = self.links {
            if !self.may_name_a_local(source, config) {
                barrier.writes = false;
            } else if let Some(name) = local.word
                && (local.braced || !name.contains(['$', '[']))
            {
                links.borrow_mut().insert(name.to_owned());
                barrier.writes = false;
            }
        }
        barrier
    }

    /// Whether `source` may come to name some variable of the frame the code
    /// runs in: not an element of an array it spells, a name it qualifies, or
    /// a name the object system qualifies (`[my varname x]`).
    fn may_name_a_local(self, source: &str, config: LexerConfig) -> bool {
        if !names_a_dynamic_variable(source) {
            return false;
        }
        let base = split_written_element_ref(source).map_or(source, |(base, _)| base);
        let qualified = name_word_pattern(base, config)
            .iter()
            .any(|piece| matches!(piece, NamePiece::Literal(text) if text.contains("::")));
        self.global_frame || !(qualified || self.names_an_object_variable(source))
    }

    fn names_an_object_variable(self, source: &str) -> bool {
        if !source.starts_with('[') || command_substitution_end(source, 0) != Some(source.len()) {
            return false;
        }
        let run = crate::ir_helpers::text_command_substitutions(source, self.registry);
        run.commands.last().is_some_and(|words| {
            matches!(words.as_slice(), [head, method, ..]
                if self.registry.method_dispatch_keyword(&head.text)
                    == Some(tcl_registry::MethodDispatchKind::SelfDispatch)
                    && tcl_registry::definer::DefinerFamily::TclOo
                        .object_variable_name_methods()
                        .contains(&method.text.as_str()))
        })
    }

    /// The frame effect the document's declaration states for the command
    /// whose head is spelled `command`, when the catalogue does not hold it
    /// and the document declares it as a plain call: what the catalogue's
    /// [`tcl_registry::CommandSpec::frame_effect`] is for a command it holds.
    fn declared_frame_effect(self, command: &str) -> Option<FrameEffectSpec> {
        self.declared
            .get(&tcl_syntax::naming::normalise_qualified_name(command))
            .copied()
            .flatten()
    }
}

fn scan_statement(
    stmt: &Statement,
    commands: Commands<'_>,
    barrier: &mut DynamicNameBarrier,
    config: LexerConfig,
    direct_roles: bool,
) {
    match stmt {
        Statement::Call {
            command,
            canonical_command,
            args,
            tokens,
            ..
        }
        | Statement::Barrier {
            command,
            canonical_command,
            args,
            tokens,
            ..
        } => {
            if direct_roles && crate::ssa::is_foreach_header(stmt) {
                scan_loop_header(command, args, tokens.as_ref(), commands, barrier, config);
            }
            // `args` is the segmenter's *reconstructed* text, which cannot
            // tell a brace-quoted `{$a}` (literal) from a substituted `$a`;
            // the per-word token kinds can — asked via the shared
            // `CommandTokens::arg_is_braced_literal`.
            let braced: Option<Vec<bool>> = tokens.as_ref().map(|t| {
                (0..args.len())
                    .map(|i| t.arg_is_braced_literal(i))
                    .collect()
            });
            // `command` likewise reports the head word's *content*, so a
            // substituted head (`$cmd length foo`) arrives spelled as whatever
            // variable it reads — resolving that against the registry would
            // answer for a command that never runs (see the module docs).
            let head_dynamic = tokens
                .as_ref()
                .and_then(|t| t.argv_kinds.first())
                .is_some_and(|kind| {
                    matches!(kind, tcl_lexer::TokenType::Var | tcl_lexer::TokenType::Cmd)
                });
            if direct_roles && !head_dynamic {
                let words = CommandWords {
                    args,
                    braced: braced.as_deref(),
                };
                scan_command(command, &words, commands, barrier, (0, config));
                // A lowered loop's header holds its lists alone, not the
                // words that name its variables: `computed_binders` answers.
                if !matches!(
                    stmt,
                    Statement::Call {
                        foreach_groups: Some(_),
                        ..
                    }
                ) {
                    barrier.writes |= binds_a_computed_name(command, &words, commands.registry);
                }
            }
            let regex = if direct_roles {
                crate::ir_helpers::braced_regex_arguments(
                    canonical_command.as_deref().unwrap_or(command.as_str()),
                    args,
                    tokens.as_ref(),
                    commands.registry,
                )
            } else {
                Vec::new()
            };
            for (index, arg) in args.iter().enumerate() {
                if !regex.contains(&index) {
                    scan_text(arg, commands, barrier, 0, config);
                }
            }
        }
        Statement::AssignConst { value, .. } | Statement::AssignValue { value, .. } => {
            scan_text(value, commands, barrier, 0, config);
        }
        Statement::AssignExpr { expr, .. } | Statement::ExprEval { expr, .. } => {
            scan_expr(expr, commands, barrier, config);
        }
        Statement::Return { value, expr, .. } => {
            if let Some(v) = value {
                scan_text(v, commands, barrier, 0, config);
            }
            if let Some(e) = expr {
                scan_expr(e, commands, barrier, config);
            }
        }
        // A non-lowered `switch`'s subject is a word; its arm bodies are
        // reached by the caller's `nested_bodies` descent.
        Statement::Switch { subject, .. } => {
            scan_text(subject, commands, barrier, 0, config);
        }
        // `Incr` names its target literally: `try_lower_incr` declines the
        // specialisation for a computed name word, as `lower_set` does, and
        // falls back to `Call`. The commands its amount runs, and those of
        // the other statements' words, are walked below.
        _ => {}
    }
    barrier.writes |= binds_a_computed_list(stmt);
    // Every command the statement's words run, those of the bodies they run
    // in this frame (`[catch {foreach $v …}]`) included, wherever the words
    // stand: an `incr` amount, a quoted operand of an expression.
    let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, commands.registry);
    scan_commands(&embedded, commands, barrier, config);
    let own = crate::ir_helpers::own_script_commands(stmt, commands.registry, None);
    scan_commands(&own, commands, barrier, config);
}

fn scan_commands(
    embedded: &crate::ir_helpers::EvaluatedCommandSubstitutions,
    commands: Commands<'_>,
    barrier: &mut DynamicNameBarrier,
    config: LexerConfig,
) {
    for words in embedded.all_commands() {
        *barrier = barrier.union(invocation_barrier(words, commands, config));
    }
}

/// Scan the header of an ensemble's loop (`array for {k v} $n …`) as the
/// invocation it stands for: the builder joins the head and its subcommand and
/// keeps only the list words.
fn scan_loop_header(
    command: &str,
    lists: &[String],
    tokens: Option<&crate::ir::CommandTokens>,
    commands: Commands<'_>,
    barrier: &mut DynamicNameBarrier,
    config: LexerConfig,
) {
    let Some((head, subcommand)) = command.split_once(' ') else {
        return;
    };
    let mut args = vec![subcommand.to_owned(), String::new()];
    args.extend(lists.iter().cloned());
    args.push(String::new());
    let mut braced = vec![false, true];
    braced
        .extend((0..lists.len()).map(|list| tokens.is_some_and(|t| t.arg_is_braced_literal(list))));
    braced.push(true);
    let words = CommandWords {
        args: &args,
        braced: Some(&braced),
    };
    scan_command(head, &words, commands, barrier, (0, config));
}

fn scan_expr(
    expr: &ExprNode,
    commands: Commands<'_>,
    barrier: &mut DynamicNameBarrier,
    config: LexerConfig,
) {
    let mut cmds = Vec::new();
    crate::ir_helpers::collect_expr_commands(expr, &mut cmds);
    for cmd_text in &cmds {
        let trimmed = cmd_text.trim();
        let inner = trimmed
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(trimmed);
        scan_script_text(inner, commands, barrier, 0, config);
    }
}

/// Scan a word's raw text for nested `[…]` command substitutions.
fn scan_text(
    text: &str,
    commands: Commands<'_>,
    barrier: &mut DynamicNameBarrier,
    depth: u32,
    config: LexerConfig,
) {
    // Native-stack safety net: `[a [b [c …]]]` nests inside one word. This is
    // a soundness fact, not a best-effort diagnostic: past the cap the unread
    // suffix may contain any dynamic read, write, or destroy. Fail closed for
    // every consumer rather than treating a bounded walk as a proof that no
    // barrier exists.
    if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        *barrier = barrier.union(DynamicNameBarrier::OPAQUE_SCRIPT);
        return;
    }
    for inner in crate::var_refs::command_subst_texts_with_config(text, config) {
        scan_script_text(&inner, commands, barrier, depth + 1, config);
    }
}

/// Scan a run of script text (a `[…]` substitution's own content) for
/// dynamic-name accesses, then descend into whatever `[…]` it nests.
fn scan_script_text(
    text: &str,
    commands: Commands<'_>,
    barrier: &mut DynamicNameBarrier,
    depth: u32,
    config: LexerConfig,
) {
    if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        *barrier = barrier.union(DynamicNameBarrier::OPAQUE_SCRIPT);
        return;
    }
    for words in crate::ir_helpers::tokenise_command_words(text, config) {
        let Some((command, args)) = words.split_first() else {
            continue;
        };
        // A substituted head names an unknown command (see the module docs).
        if command.substituted {
            continue;
        }
        // The *raw* spelling is what carries the name-position `$` / `[`; the
        // content spelling has already dropped it.
        let arg_texts: Vec<String> = args.iter().map(|w| w.raw.clone()).collect();
        let braced: Vec<bool> = args.iter().map(|w| w.braced_literal).collect();
        let words = CommandWords {
            args: &arg_texts,
            braced: Some(&braced),
        };
        scan_command(&command.text, &words, commands, barrier, (depth, config));
        barrier.writes |= binds_a_computed_name(&command.text, &words, commands.registry);
    }
    // The script's own words may nest further substitutions; `text` still has
    // their brackets intact (a word's raw spelling does not — a delimited
    // token's closer sits one past its span), so recurse from here.
    scan_text(text, commands, barrier, depth, config);
}

/// The computed-name facts the invocation `words` raises itself, its nested
/// substitutions left to the walk that recovered it.
pub(crate) fn invocation_barrier(
    words: &[crate::ir_helpers::CommandWord],
    commands: Commands<'_>,
    config: LexerConfig,
) -> DynamicNameBarrier {
    let mut barrier = DynamicNameBarrier::default();
    if let Some((command, args)) = words.split_first()
        && !command.substituted
    {
        let texts: Vec<String> = args.iter().map(|word| word.raw.clone()).collect();
        let braced: Vec<bool> = args.iter().map(|word| word.braced_literal).collect();
        let words = CommandWords {
            args: &texts,
            braced: Some(&braced),
        };
        scan_command(&command.text, &words, commands, &mut barrier, (0, config));
        barrier.writes |= binds_a_computed_name(&command.text, &words, commands.registry);
    }
    barrier
}

/// The computed-name facts one command as written raises itself, without the
/// commands nested in it: for a consumer that works on the source text and has
/// no function unit. The keys of a dictionary that a command turns into
/// variables (`dict with d {}`) are such names too. `global_frame` says whether
/// the command runs in the global frame.
#[must_use]
pub fn written_command_barrier(
    command: &crate::segmenter::SegmentedCommand,
    registry: &CommandRegistry,
    config: LexerConfig,
    global_frame: bool,
) -> DynamicNameBarrier {
    let mut barrier = DynamicNameBarrier::default();
    let braced: Vec<bool> = command
        .arg_tokens()
        .iter()
        .zip(command.arg_single_token())
        .map(|(token, single)| token.kind == tcl_lexer::TokenType::Str && *single)
        .collect();
    let words = CommandWords {
        args: command.args(),
        braced: Some(&braced),
    };
    let declared = DeclaredFrameEffects::default();
    let commands = Commands {
        registry,
        declared: &declared,
        global_frame,
        links: None,
        spelled_scripts: false,
    };
    scan_command(command.name(), &words, commands, &mut barrier, (0, config));
    barrier.writes |= binds_a_computed_name(command.name(), &words, registry)
        || registry
            .get(command.name())
            .and_then(|spec| spec.resolve_subcommand(command.args().first()?))
            .is_some_and(|sub| sub.analyser_hook == Some(AnalyserHookId::DictWith));
    barrier
}

/// Raise the flags a frame-crossing command imposes on the frame it is
/// *written in*.
///
/// * [`FrameArgLayout::ScriptInCurrentFrame`] — `eval $body` runs unreadable
///   code right here.
/// * [`FrameArgLayout::OpaqueCallerVars`] — `argparse` creates locals in the
///   frame that called it, which *is* this one.
/// * [`FrameArgLayout::ScriptInSelectedFrame`] (`uplevel`) runs its script
///   somewhere else, unless the level word selects this very frame
///   (`uplevel 0 $body`), or the global frame (`uplevel #0 $body`), whose
///   names a proc cannot separate from its own bare locals.
/// * [`FrameArgLayout::AliasPairs`] (`upvar`) binds a statically named local,
///   which stands for any variable of this frame when the level selects it and
///   the source is computed (`upvar 0 $name x`). A computed element or
///   namespace variable (`upvar 0 a($i) x`) counts too: an alias made inside a
///   nested command is recorded nowhere else.
fn scan_frame_effect(
    frame: FrameEffectSpec,
    args: &[&str],
    arg_braced: Option<&[bool]>,
    commands: Commands<'_>,
    barrier: &mut DynamicNameBarrier,
    config: LexerConfig,
) {
    match frame.layout {
        // Every caller-frame variable `argparse` creates is named from its
        // definition-list mini-language, which nothing here interprets.
        FrameArgLayout::OpaqueCallerVars => barrier.writes = true,
        FrameArgLayout::ScriptInCurrentFrame => {
            if !commands.spelled_scripts && script_words_are_opaque(args, arg_braced, 0) {
                *barrier = barrier.union(DynamicNameBarrier::OPAQUE_SCRIPT);
            }
        }
        FrameArgLayout::ScriptInSelectedFrame => {
            let taken = frame.level_word_len(args);
            let (level, script) = frame.resolve(args);
            // A caller-frame or further-up `uplevel` is the callee's effect
            // on *its* caller, summarised per proc and applied at call
            // sites; it does not blind the frame it is written in.
            if !level.is_current_frame() && !level.is_global_frame()
                || level.is_current_frame() && commands.spelled_scripts
            {
                return;
            }
            // Where only the variables of this frame count, the global ones are
            // others in a procedure; the bindings of `global` say which it links.
            if level.is_global_frame()
                && commands.links.is_some()
                && (!commands.global_frame || commands.spelled_scripts)
            {
                return;
            }
            if script_words_are_opaque(script, arg_braced, taken) {
                *barrier = barrier.union(DynamicNameBarrier::OPAQUE_SCRIPT);
            }
        }
        FrameArgLayout::AliasPairs => {
            let taken = frame.level_word_len(args);
            let (level, pairs) = frame.resolve(args);
            // An alias of a computed name in this very frame, which `#0` names
            // in the global one and a computed level may name in any, stands
            // for any variable of it. `Dynamic` is also the answer for a level
            // that is only escaped (`upvar \#0 $name x`, as Tcl's own
            // libraries spell it).
            let global_frame = commands.global_frame;
            let computed_level = level == FrameLevel::Dynamic
                && (global_frame || script_words_are_opaque(&args[..taken], arg_braced, 0));
            if !(level.is_current_frame()
                || (global_frame && level.is_global_frame())
                || computed_level)
            {
                return;
            }
            for (index, pair) in pairs.chunks(2).enumerate() {
                let source = taken + 2 * index;
                if script_words_are_opaque(&pair[..1], arg_braced, source) {
                    let local = LinkLocal {
                        word: pair.get(1).copied(),
                        braced: is_braced(arg_braced, source + 1),
                    };
                    *barrier = barrier.union(commands.link_barrier(pair[0], local, config));
                }
            }
        }
    }
}

/// Whether a script assembled from `words` is code this analysis cannot
/// read — i.e. any word substitutes.
///
/// A brace-quoted word is source text the ordinary walkers already see (the
/// lowering inlines it), so a fully literal script is not a barrier.
/// `offset` is where `words` starts within the original argument list, so
/// the per-word `braced` flags line up.
fn script_words_are_opaque(words: &[&str], arg_braced: Option<&[bool]>, offset: usize) -> bool {
    words
        .iter()
        .enumerate()
        .any(|(i, w)| !is_braced(arg_braced, offset + i) && (w.contains('$') || w.contains('[')))
}

fn is_braced(arg_braced: Option<&[bool]>, index: usize) -> bool {
    arg_braced
        .and_then(|braced| braced.get(index))
        .copied()
        .unwrap_or(false)
}

/// One call's argument words, as [`scan_command`] reads them.
#[derive(Clone, Copy)]
struct CommandWords<'a> {
    /// The argument texts.
    args: &'a [String],
    /// When present, whether each argument is a single brace-quoted word —
    /// a distinction the segmenter's reconstructed `args` text has already
    /// erased, and the one thing that separates a literal name or template
    /// (`set {$n} 1`, `subst {$a}`) from a substituted one (`set $n 1`,
    /// `subst $a`).
    braced: Option<&'a [bool]>,
}

/// Whether a word of `command` that lists the variables a loop or a handler
/// binds substitutes.
fn binds_a_computed_name(
    command: &str,
    words: &CommandWords<'_>,
    registry: &CommandRegistry,
) -> bool {
    role_words(command, words, ArgRole::LoopVarList, registry)
        .into_iter()
        .any(|index| {
            words
                .args
                .get(index)
                .is_some_and(|word| script_words_are_opaque(&[word], words.braced, index))
        })
}

/// The indices of the words of `command` in `role`, those of its clauses
/// included.
fn role_words(
    command: &str,
    words: &CommandWords<'_>,
    role: ArgRole,
    registry: &CommandRegistry,
) -> Vec<usize> {
    let args: Vec<&str> = words.args.iter().map(String::as_str).collect();
    let mut indices = registry.arg_indices_for_role(command, &args, role);
    for clause in registry
        .clause_plan(command, &args)
        .into_iter()
        .flat_map(|plan| plan.clauses)
    {
        if let Some(index) = clause.operand(role)
            && !indices.contains(&index)
        {
            indices.push(index);
        }
    }
    indices
}

/// Apply the registry's name-role answers for one `command args…` call,
/// `at` the bracket depth and lexer configuration its script is read under.
fn scan_command(
    command: &str,
    words: &CommandWords<'_>,
    commands: Commands<'_>,
    barrier: &mut DynamicNameBarrier,
    at: (u32, LexerConfig),
) {
    let CommandWords {
        args,
        braced: arg_braced,
    } = *words;
    let spec = commands.registry.get(command);
    let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
    if let Some(frame) = spec.map_or_else(
        || commands.declared_frame_effect(command),
        |spec| spec.frame_effect,
    ) {
        scan_frame_effect(frame, &arg_strs, arg_braced, commands, barrier, at.1);
    }
    let Some(spec) = spec else {
        return;
    };
    let destroys = spec.traits.contains(Traits::DESTROYS_VARIABLE);
    // `incr $n` / `dict lappend $n k v` fold the selected cell's current value
    // into the one they store, so a computed target is a read of any name too.
    let reads_before_write = commands
        .registry
        .call_traits(command, &arg_strs)
        .contains(Traits::READS_BEFORE_WRITE);
    // A brace-quoted word is Tcl's literal spelling for a name that contains
    // `$` or `[`: `set {$n} v` creates a variable *called* `$n`, unrelated to
    // `n` (tclsh 9.0.4 / 8.6.14: `set {$n} v; info exists {$n}` → 1 while
    // `info exists n` → 0). Such a name is statically known, so it is not a
    // barrier — reading the word's text alone would see the `$` and blind the
    // whole function for code that only ever names variables statically.
    let dynamic_name_at = |idx: usize| {
        !is_braced(arg_braced, idx)
            && arg_strs
                .get(idx)
                .is_some_and(|w| names_a_dynamic_variable(w))
    };

    for idx in commands
        .registry
        .arg_indices_for_role(command, &arg_strs, ArgRole::VarWrite)
    {
        if dynamic_name_at(idx) {
            if destroys {
                // An unbind fails where its name is not set, so it reads that.
                barrier.destroys = true;
                barrier.reads = true;
            } else {
                barrier.writes = true;
                barrier.reads |= reads_before_write;
            }
        }
    }
    for idx in commands
        .registry
        .arg_indices_for_role(command, &arg_strs, ArgRole::VarRead)
    {
        if dynamic_name_at(idx) {
            barrier.reads = true;
        }
    }
    // `namespace upvar NS $cell m` in the global frame may alias a variable of
    // that frame, as `upvar #0` does; anywhere else the cell is no local.
    if commands.global_frame
        && arg_strs
            .first()
            .and_then(|word| spec.resolve_subcommand(word))
            .is_some_and(|sub| sub.creates_scope_alias)
    {
        for cell in commands
            .registry
            .arg_indices_for_role(command, &arg_strs, ArgRole::VarCell)
            .into_iter()
            .filter(|&cell| dynamic_name_at(cell))
        {
            let local = LinkLocal {
                word: arg_strs.get(cell + 1).copied(),
                braced: is_braced(arg_braced, cell + 1),
            };
            *barrier = barrier.union(commands.link_barrier(arg_strs[cell], local, at.1));
        }
    }
    // An ENUMERATING variable introspection — an
    // [`Traits::INTROSPECTS_BY_NAME`] subcommand that names no specific
    // variable (`info locals` / `info vars` / `info globals`, all
    // pattern-only) — observes which variables *exist* in the frame, so
    // every store is observable: deleting a "dead" `set longvariable 1`
    // changes what `info locals` returns.
    // Subcommands that do take a name argument (`info exists x`) are
    // covered precisely by the `VarRead` role walk above and raise
    // nothing here.  A dynamic subcommand word (`info $sub`) could be any
    // of them, so it counts as enumerating.
    let introspecting: Vec<&str> = commands
        .registry
        .subcommands_with_trait(command, Traits::INTROSPECTS_BY_NAME);
    if !introspecting.is_empty() {
        let enumerating = match arg_strs.first() {
            Some(word) if !word.contains('$') && !word.contains('[') => {
                introspecting.contains(word)
                    && spec.subcommand(word).is_some_and(|sub| {
                        sub.arg_roles
                            .iter()
                            .all(|(_, role)| !matches!(role, ArgRole::VarRead | ArgRole::VarWrite))
                    })
            }
            Some(_) => true, // dynamic subcommand word — assume the worst.
            None => false,
        };
        if enumerating {
            barrier.reads = true;
        }
    }
    if spec.traits.contains(Traits::PERFORMS_SUBSTITUTION) {
        scan_template(command, &arg_strs, arg_braced, commands, barrier, at);
    }
    let expression = role_words(command, words, ArgRole::Expr, commands.registry)
        .into_iter()
        .filter(|&index| arg_braced.is_none_or(|braced| braced.get(index) != Some(&true)))
        .filter_map(|index| arg_strs.get(index).copied())
        .collect::<Vec<_>>()
        .join(" ");
    *barrier = barrier.union(built_expression_barrier(&expression, at.1));
}

/// What an expression built by substitution reads: the escaped `$` of
/// `expr "\$$v + 1"` starts a reference, and an escaped `[` a script, whose
/// text is known only at run time.
fn built_expression_barrier(expression: &str, config: LexerConfig) -> DynamicNameBarrier {
    let mut barrier = DynamicNameBarrier::default();
    let mut substitutes = false;
    let mut at = 0;
    while let Some(offset) = expression[at..].find(['\\', '$', '[']) {
        at += offset;
        let end = match expression.as_bytes()[at] {
            b'\\' => {
                let end = backslash_escape_end_in(expression, at, config.escapes);
                match backslash_subst_in(&expression[at..end], config.escapes).as_ref() {
                    "$" => barrier.reads = true,
                    "[" => barrier = DynamicNameBarrier::OPAQUE_SCRIPT,
                    _ => {}
                }
                Some(end)
            }
            b'$' => var_ref_extent(expression.as_bytes(), at, config).map(|extent| extent.end),
            _ => Some(command_substitution_end(expression, at).unwrap_or(expression.len())),
        };
        substitutes |= end.is_some() && expression.as_bytes()[at] != b'\\';
        at = end.unwrap_or(at + 1);
    }
    if substitutes {
        barrier
    } else {
        DynamicNameBarrier::default()
    }
}

/// A template-expanding command (`subst`) performs substitution over its
/// template word, as the call's template-word plan says. A literal template
/// names its reads in its text, which the ordinary scanners see, and each
/// `[…]` region it runs is script in this frame, scanned here. A computed
/// one reads names that come from run-time data whenever variable or
/// command substitution runs over it — `[subst $[subst $locVar]]` is exactly
/// this shape, and `subst -novariables $t` still runs `[set x]` — so every
/// local is reachable; `subst -nocommands -novariables $t` reads none. A
/// call with no plan to read keeps the conservative answer: any substituted
/// word past the switches reads.
fn scan_template(
    command: &str,
    args: &[&str],
    arg_braced: Option<&[bool]>,
    commands: Commands<'_>,
    barrier: &mut DynamicNameBarrier,
    (depth, config): (u32, LexerConfig),
) {
    use crate::value_transfer::SourceWord;
    let source = |index: usize| {
        let braced = arg_braced
            .and_then(|b| b.get(index))
            .copied()
            .unwrap_or(false);
        SourceWord::of(args.get(index).copied(), braced)
    };
    match crate::value_transfer::literal_template_plan(commands.registry, command, args, source) {
        Some(plan) => {
            if plan.dynamic && (plan.kinds.variables || plan.kinds.commands) {
                barrier.reads = true;
            }
            for region in &plan.script_regions {
                scan_script_text(&region.script.script, commands, barrier, depth + 1, config);
            }
        }
        None => {
            if args.iter().enumerate().any(|(index, word)| {
                !word.starts_with('-') && source(index) == SourceWord::Substituted
            }) {
                barrier.reads = true;
            }
        }
    }
}

#[cfg(test)]
mod braced_var_close_rule_tests {
    use tcl_dialect::BracedVarStyle::{FirstClose, Tcl9Nesting};

    fn can_spell(word: &str, cell: &str, braced_var: tcl_dialect::BracedVarStyle) -> bool {
        let config = tcl_lexer::LexerConfig {
            braced_var,
            ..tcl_lexer::LexerConfig::default()
        };
        super::dynamic_variable_word_can_spell(word, cell, config)
    }

    /// The wildcard extents come from the shared owner, so the
    /// *literal* characters that bound what a dynamic word can spell move with
    /// the release.
    ///
    /// Under the default (9.x) rule `${a{b}c}` is one wildcard and can spell
    /// any cell; under 8.x the name ends at the first `}` and the literal `c}`
    /// remains, which no ordinary cell name ends with. A narrower pattern is
    /// the unsafe direction: it judges a cell the word really can reach as out
    /// of reach, and rename proceeds.
    #[test]
    fn wildcard_extent_follows_the_release_close_rule() {
        assert!(can_spell("${a{b}c}", "::v", Tcl9Nesting));
        assert!(!can_spell("${a{b}c}", "::v", FirstClose));
        // With the 8.x remainder actually present in the cell name, the
        // narrower pattern does match — the literal run is the whole bound.
        assert!(can_spell("${a{b}c}", "::xc}", FirstClose));
    }

    /// A run of colons continues a bare name whole: `$a:::b` is one
    /// substitution naming `a:::b` (Tcl 8.4.20 through 9.1.0), not `$a::`
    /// followed by the literal `:b`, so it can spell any cell.
    #[test]
    fn bare_wildcard_takes_the_whole_colon_run() {
        assert!(can_spell("$a:::b", "::v", Tcl9Nesting));
        // A lone `:` ends the name, so `:b` stays a literal bound.
        assert!(!can_spell("$a:b", "::v", Tcl9Nesting));
    }

    /// The bare name follows the document's name grammar: `$aŁx` is one
    /// substitution in Tcl 8.4.20 (so it can spell any cell) and `$a` then
    /// the literal `Łx` in 8.5–9.1. A `$` naming nothing is literal text in
    /// every release, so `v$` spells only a name holding that `$`.
    #[test]
    fn bare_wildcard_follows_the_name_grammar() {
        let tcl84 = tcl_lexer::LexerConfig {
            var_syntax: tcl_dialect::VarSyntax::Tcl84,
            ..tcl_lexer::LexerConfig::default()
        };
        let tcl9 = tcl_lexer::LexerConfig::default();
        assert!(super::dynamic_variable_word_can_spell("$aŁx", "::v", tcl84));
        assert!(!super::dynamic_variable_word_can_spell("$aŁx", "::v", tcl9));
        assert!(!super::dynamic_variable_word_can_spell("v$", "::v", tcl9));
        assert!(super::dynamic_variable_word_can_spell("v$", "::v$", tcl9));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// These cases carry no `{`/`}`/`\\` in a `${…}` name, so both release
    /// rules answer alike; pin them to the default document's rule.
    fn dynamic_variable_word_can_spell(word: &str, cell: &str) -> bool {
        super::dynamic_variable_word_can_spell(word, cell, tcl_lexer::LexerConfig::default())
    }

    fn barrier_for(src: &str) -> DynamicNameBarrier {
        barrier_for_dialect(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
    }

    /// The barrier for `src` analysed **as** `dialect` — registry, lexer
    /// config, and expression grammar all that dialect's, which is the
    /// configuration a real host builds.
    fn barrier_for_dialect(
        src: &str,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> DynamicNameBarrier {
        let registry = tcl_registry::model::ingress::static_context_for_profile(dialect).commands();
        let cu = crate::compilation_unit::CompilationUnit::build_for_profile(
            src, registry, false, dialect,
        );
        let fu = cu.procedures.values().next().unwrap_or(&cu.top_level);
        dynamic_name_barrier(&fu.cfg, registry, lexer_config_for(registry))
    }

    #[test]
    fn braced_substitution_is_dynamic_plain_name_is_not() {
        // `${x}` is a substitution, not a literal name — tclsh 9.0.4 / 8.6.14:
        // `set x foo; set ${x} bar; info exists foo` → 1.
        assert!(names_a_dynamic_variable("${x}"));
        assert!(!names_a_dynamic_variable("plain"));
        assert!(!names_a_dynamic_variable(""));
    }

    #[test]
    fn qualified_name_with_a_dynamic_namespace_binds_a_static_tail() {
        // `variable ${name}::graphAttr` creates the local `graphAttr`
        // whatever `$name` holds, so no other local becomes reachable.
        assert!(!names_a_dynamic_variable("${name}::graphAttr"));
        assert!(names_a_dynamic_variable("::ns::${tail}"));
    }

    #[test]
    fn array_element_with_dynamic_key_is_not_a_name_barrier() {
        // The base array `a` is statically named; only the element key is
        // computed, which the place model already tracks.
        assert!(!names_a_dynamic_variable("a($k)"));
        assert!(names_a_dynamic_variable("a(b)c$k"));
        assert!(names_a_dynamic_variable(r"a\($k)"));
        assert!(names_a_dynamic_variable(r"a($k\)"));
        assert!(names_a_dynamic_variable("$a(k)"));
    }

    #[test]
    fn substituted_and_bracketed_names_are_dynamic() {
        assert!(names_a_dynamic_variable("$x"));
        assert!(names_a_dynamic_variable("[string trim $x]"));
        assert!(names_a_dynamic_variable("pre$x"));
    }

    // Per-site provenance: which cells a dynamic name word can actually
    // spell.  `true` is the abstention (could reach it), `false` is the proof
    // it cannot.

    /// TP (must stay refused): a bare substitution is a lone wildcard, so it
    /// reaches every spelling of every cell.
    #[test]
    fn a_bare_substitution_can_spell_any_cell() {
        for word in ["$n", "${n}", "[pick]"] {
            assert!(dynamic_variable_word_can_spell(word, "::ns::v"), "{word}");
            assert!(
                dynamic_variable_word_can_spell(word, "::a::b::deep"),
                "{word}"
            );
        }
    }

    /// TN: a written namespace prefix confines the name — a substitution
    /// cannot escape it.
    ///
    /// tclsh-proof (8.6.14): `namespace eval ::ns {variable v 1}; namespace
    /// eval ::other {}; set n {::ns::v}; set ::other::$n 99` fails with
    /// `can't set "::other::::ns::v": parent namespace doesn't exist` — the
    /// value is appended under the prefix, never resolved as an absolute
    /// name.  `set ::other::$n` with `n` = `sub::x` writes `::other::sub::x`.
    #[test]
    fn a_written_namespace_prefix_confines_the_name() {
        assert!(!dynamic_variable_word_can_spell("::other::$n", "::ns::v"));
        assert!(!dynamic_variable_word_can_spell("::other::${n}", "::ns::v"));
        // …and still reaches cells that really are under it, at any depth.
        assert!(dynamic_variable_word_can_spell("::other::$n", "::other::v"));
        assert!(dynamic_variable_word_can_spell(
            "::other::$n",
            "::other::sub::x"
        ));
    }

    /// TN: a written affix constrains the name the same way.
    ///
    /// tclsh-proof (8.6.14): `namespace eval ::ns {variable total 5}; set j
    /// 1; set v$j 2` leaves `info vars ::v*` = `::v1` and `::ns::total`
    /// untouched.
    #[test]
    fn a_written_affix_constrains_the_name() {
        assert!(!dynamic_variable_word_can_spell("v$j", "::ns::total"));
        // `${j}_count`, not `$j_count` — the latter is the single variable
        // `j_count`, so it is one wildcard with no written affix at all.
        assert!(!dynamic_variable_word_can_spell(
            "${j}_count",
            "::ns::total"
        ));
        assert!(dynamic_variable_word_can_spell("$j_count", "::ns::total"));
        // TP guard: the affix is satisfiable, so the abstention stands — an
        // empty substitution collapses (`set i {}; set v$i 1` -> `info exists
        // v` is 1 on 8.6.14).
        assert!(dynamic_variable_word_can_spell("v$j", "::ns::v"));
        assert!(dynamic_variable_word_can_spell("v$j", "::ns::verbose"));
        assert!(dynamic_variable_word_can_spell("$j", "::ns::total"));
    }

    /// TN: a *relative* prefix is a prefix too — `b::$m` names something
    /// under some `…::b`, so a cell with no `b` segment is out of reach.
    #[test]
    fn a_relative_prefix_still_excludes_unrelated_cells() {
        assert!(!dynamic_variable_word_can_spell("b::$m", "::ns::v"));
        assert!(dynamic_variable_word_can_spell("b::$m", "::a::b::tail"));
    }

    /// The relative spellings count: a cell written from inside its own
    /// namespace is a bare tail, so a wildcard-tail word reaches it.
    #[test]
    fn every_relative_spelling_of_the_cell_is_considered() {
        assert!(dynamic_variable_word_can_spell("ns::$t", "::ns::v"));
        assert!(dynamic_variable_word_can_spell("$t", "::ns::v"));
        assert!(!dynamic_variable_word_can_spell("nz::$t", "::ns::v"));
    }

    /// An element suffix is not part of the variable name.
    #[test]
    fn the_element_suffix_is_not_part_of_the_name() {
        assert!(dynamic_variable_word_can_spell("$a(k)", "::ns::v"));
        assert!(!dynamic_variable_word_can_spell(
            "::other::$a(k)",
            "::ns::v"
        ));
    }

    #[test]
    fn plain_proc_has_no_barrier() {
        assert!(barrier_for("proc f {} { set a 1; return $a }\n").is_clear());
    }

    #[test]
    fn dynamic_set_sets_the_write_flag_only() {
        let b = barrier_for("proc f {n} { set $n 1; return ok }\n");
        assert!(b.writes, "`set $n 1` is a dynamic write");
        assert!(!b.reads);
        assert!(!b.destroys);
    }

    #[test]
    fn dynamic_one_arg_set_sets_the_read_flag_only() {
        let b = barrier_for("proc f {n} { return [set $n] }\n");
        assert!(b.reads, "`[set $n]` is a dynamic read");
        assert!(!b.writes);
        assert!(!b.destroys);
    }

    #[test]
    fn dynamic_read_modify_write_sets_the_write_and_read_flags() {
        for src in [
            "proc f {n} { incr $n; return ok }\n",
            "proc f {n} { return [lappend ${n}(k) v] }\n",
            "proc f {n} { dict incr $n k; return ok }\n",
            "proc f {n} { dict set $n k v; return ok }\n",
        ] {
            let b = barrier_for(src);
            assert!(b.writes && b.reads && !b.destroys, "{src}: {b:?}");
        }
    }

    #[test]
    fn dynamic_unset_sets_the_destroy_flag_only() {
        let b = barrier_for("proc f {n} { unset $n; return ok }\n");
        assert!(b.destroys, "`unset $n` is a dynamic destroy");
        assert!(!b.writes);
    }

    #[test]
    fn dynamic_subst_template_sets_the_read_flag() {
        let b = barrier_for("proc f {t} { return [subst $t] }\n");
        assert!(b.reads, "`subst $t` can dereference any name");
    }

    /// The barrier reads the call's template-word plan: a computed
    /// template reads any name only when variable or command substitution
    /// runs over it, so `subst -nocommands -novariables $t` no longer blinds
    /// every read, while `subst -novariables $t` still does — its `[set x]`
    /// reads `x` (tclsh 8.4 to 9.1: `proc f {t} {set x 1; return [subst
    /// -novariables $t]}; f {[set x]}` is `1`, and removing the `set` as a
    /// dead store makes it raise) — as `subst -nocommands $t` and `subst $t`
    /// do; a braced template's `[…]` region is script in this frame and is
    /// scanned as such.
    #[test]
    fn a_computed_template_blinds_reads_while_it_substitutes() {
        let off = barrier_for("proc f {t} { return [subst -nocommands -novariables $t] }\n");
        assert!(!off.reads, "no variable of the template is read");
        assert!(barrier_for("proc f {t} { return [subst -novariables $t] }\n").reads);
        assert!(barrier_for("proc f {t} { return [subst -nocommands $t] }\n").reads);
        assert!(barrier_for("proc f {t} { return [subst $t] }\n").reads);
        assert!(
            barrier_for("proc f {n} { return [subst {x[set $n]}] }\n").reads,
            "the region's own dynamic read"
        );
    }

    #[test]
    fn an_expression_built_by_substitution_reads_a_name_of_run_time() {
        let read = |body: &str| barrier_for(&format!("proc f {{v}} {{ {body} }}\n"));
        for body in [
            r#"return [expr "\$$v + 1"]"#,
            r"expr \$$v",
            r#"set q [expr "\x24[set v]"]"#,
            r#"if "\$$v" {puts y}"#,
            r#"while "\$$v" {break}"#,
            r#"puts [if "\$$v" {puts y}]"#,
        ] {
            assert!(read(body).reads && !read(body).writes, "{body}");
        }
        assert!(read(r#"expr "\[incr $v\]""#).writes);
        for body in [
            r#"expr "\$v + 1""#,
            r#"expr "$v + 1""#,
            r#"expr "\"$v\" eq {a}""#,
            r#"expr {"\$$v" eq {a}}"#,
            r#"expr "[string match "\$*" $v] + 1""#,
        ] {
            assert!(read(body).is_clear(), "{body}");
        }
    }

    #[test]
    fn literal_subst_template_is_not_a_barrier() {
        let b = barrier_for("proc f {} { set a 1; return [subst {$a}] }\n");
        assert!(b.is_clear(), "a literal template names its reads");
    }

    #[test]
    fn dynamic_array_set_is_a_write_barrier() {
        let b = barrier_for("proc f {n} { array set $n {x 1} }\n");
        assert!(b.writes);
    }

    #[test]
    fn an_array_loop_over_a_dynamic_name_is_a_read_barrier() {
        let read = |word: &str| {
            let source = format!("proc f {{n}} {{ array for {{k v}} {word} {{puts $k}} }}\n");
            let profile =
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
            barrier_for_dialect(&source, profile).reads
        };
        assert!(read("$n"));
        assert!(!read("a") && !read("{$n}"));
    }

    #[test]
    fn dynamic_name_nested_in_a_command_substitution_is_seen() {
        let b = barrier_for("proc f {n} { set out {}; lappend out [set $n]; return $out }\n");
        assert!(b.reads, "the dynamic read sits inside a `[…]` argument");
    }

    #[test]
    fn dynamic_name_in_a_branch_condition_is_seen() {
        let b = barrier_for("proc f {n} { if {[set $n] eq {}} { return empty }; return full }\n");
        assert!(b.reads);
    }

    // A brace-quoted name is a *literal* name.
    //
    // tclsh 9.0.4 / 8.6.14 (identical):
    //   set {$n} v; info exists {$n} → 1 ; info exists n → 0
    //   set i 5; set {arr($i)} 1; array names arr → {$i} ; info exists arr(5) → 0

    #[test]
    fn brace_quoted_write_target_is_not_a_barrier() {
        let b = barrier_for("proc f {} { set {$n} 1; return ok }\n");
        assert!(
            b.is_clear(),
            "`set {{$n}} 1` names the literal variable `$n`, so nothing is \
computed; got {b:?}"
        );
    }

    #[test]
    fn brace_quoted_read_target_is_not_a_barrier() {
        let b = barrier_for("proc f {} { return [set {$n}] }\n");
        assert!(b.is_clear(), "got {b:?}");
    }

    #[test]
    fn brace_quoted_destroy_target_is_not_a_barrier() {
        let b = barrier_for("proc f {} { unset {$n}; return ok }\n");
        assert!(b.is_clear(), "got {b:?}");
    }

    #[test]
    fn unbraced_substituted_target_still_raises_the_write_flag() {
        // TN control for the three above: dropping the braces restores the
        // barrier, so the brace check cannot be over-applied.
        let b = barrier_for("proc f {n} { set $n 1; return ok }\n");
        assert!(b.writes, "`set $n 1` is still a dynamic write; got {b:?}");
    }

    // A computed command head is an unknown command.

    #[test]
    fn substituted_command_head_raises_no_flag() {
        // The head's content spelling is `set`, but `string length foo` is
        // what runs. Resolving the lookalike would answer for a command that
        // never executes, so the call contributes nothing — see the module
        // docs for why it raises no flag either.
        let b = barrier_for("proc f {set n} { $set $n 1; return ok }\n");
        assert!(
            b.is_clear(),
            "a computed head is an unknown command, not a computed name; got {b:?}"
        );
    }

    #[test]
    fn literal_head_with_a_computed_name_still_raises_the_write_flag() {
        // TN control: the same argument shape under a *literal* head is the
        // genuine dynamic write.
        let b = barrier_for("proc f {n} { set $n 1; return ok }\n");
        assert!(b.writes, "got {b:?}");
    }

    // The barrier is computed under the *document's* dialect.
    //
    // A tokenisation pinned to `LexerConfig::default()` would see word
    // boundaries the IR was not built from under a non-default dialect.  The
    // barrier is an optimisation-soundness fact — SCCP and every value-motion
    // pass abstain on it — so a boundary disagreement that hides a dynamic
    // write lets a constant propagate across one.

    /// The two shapes the dialects disagree about, as facts about the
    /// splitter now shared with the lowering.
    #[test]
    fn word_splitting_follows_the_dialect() {
        let words =
            |src: &str, dialect: &'static tcl_dialect::DialectProfile| -> Vec<Vec<String>> {
                crate::ir_helpers::tokenise_command_words(
                    src,
                    tcl_lexer::LexerConfig::from_grammar(dialect.grammar),
                )
                .into_iter()
                .map(|command| command.into_iter().map(|word| word.text).collect())
                .collect()
            };

        // iRules treats `}{` as a word separator; Tcl concatenates the two
        // braced groups into one word.
        assert_eq!(
            words("cmd {a}{b}", tcl_dialect::DialectProfile::irules()),
            vec![vec!["cmd", "a", "b"]],
            "an iRule splits `{{a}}{{b}}` into two words",
        );
        assert_eq!(
            words(
                "cmd {a}{b}",
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()
            ),
            vec![vec!["cmd", "ab"]],
            "Tcl welds them into one",
        );

        // `{*}` expands only where the dialect has it — never in 8.4 or an
        // iRule, where it is an ordinary (literal) word.
        assert_eq!(
            words(
                "cmd {*}$args x",
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()
            ),
            vec![vec!["cmd", "${args}", "x"]],
            "8.5+ reads `{{*}}` as the expansion marker",
        );
        assert_eq!(
            words(
                "cmd {*}$args x",
                tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile()
            ),
            vec![vec!["cmd", "*${args}", "x"]],
            "tcl8.4 has no `{{*}}` expansion",
        );
        // F5 reclassification (measurements §1/§3 row 6,
        // `docs/design/f5/bigip-irule-parser-measurements.md`): on the F5
        // fork the implicit word break wins over everything — `{*}` is
        // the literal `*` word plus the *separate* unexpanded word
        // (measured `list {*}{a b}` → `* {a b}` on TMM), never the old
        // welded `*${args}` single word and never an expansion.
        assert_eq!(
            words("cmd {*}$args x", tcl_dialect::DialectProfile::irules()),
            vec![vec!["cmd", "*", "${args}", "x"]],
            "the F5 word break splits after the literal `*`",
        );
    }

    /// The per-word facts `scan_command` reads, as the segmenter now supplies
    /// them: the written spelling (which carries the name-position `$`), the
    /// brace-literal flag (which says a `$` is *not* a substitution), and the
    /// substitution flag (which disqualifies a computed command head).
    #[test]
    fn word_facts_survive_the_segmenter_mapping() {
        let words = crate::ir_helpers::tokenise_command_words(
            "set $x {a $b}",
            tcl_lexer::LexerConfig::default(),
        )
        .remove(0);
        assert_eq!(
            words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(),
            vec!["set", "${x}", "a $b"],
        );
        assert_eq!(
            words.iter().map(|w| w.raw.as_str()).collect::<Vec<_>>(),
            vec!["set", "$x", "{a $b"],
        );
        assert_eq!(
            words.iter().map(|w| w.substituted).collect::<Vec<_>>(),
            vec![false, true, false],
        );
        assert_eq!(
            words.iter().map(|w| w.braced_literal).collect::<Vec<_>>(),
            vec![false, false, true],
        );

        // A compound word substitutes as a whole and is not a brace literal,
        // whichever fragment carries the `$`.
        for src in ["cmd a$b", "cmd {a}$b", "cmd $b-a"] {
            let word =
                crate::ir_helpers::tokenise_command_words(src, tcl_lexer::LexerConfig::default())
                    .remove(0)
                    .remove(1);
            assert!(word.substituted, "{src}");
            assert!(!word.braced_literal, "{src}");
        }
    }

    /// The soundness pin: a dynamic write inside a shape whose word
    /// boundaries are dialect-dependent still raises the write flag.
    #[test]
    fn a_dynamic_write_raises_the_barrier_under_every_dialect() {
        for dialect in ["tcl8.6", "tcl8.4", "f5-irules"] {
            let b = barrier_for_dialect(
                "proc f {n} { set $n 1; return ok }\n",
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(b.writes, "`set $n 1` is a dynamic write under {dialect}");

            // …and through a `[…]` substitution, which is where the barrier
            // walk re-splits script text itself.
            let b = barrier_for_dialect(
                "proc f {n} { set out {}; lappend out [set $n 1]; return $out }\n",
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(b.writes, "nested dynamic write missed under {dialect}");
        }
    }

    /// The dialect-dependent word shapes themselves: a `}{` weld (which only
    /// an iRule splits) and a `{*}` (which only 8.5+ expands), each wrapped
    /// around a nested dynamic write.  Whichever way the words fall, the
    /// write inside the `[…]` is still there and the barrier must find it —
    /// this is the walk re-splitting script text under the document's own
    /// config.
    #[test]
    fn dialect_specific_word_shapes_do_not_hide_a_dynamic_write() {
        for dialect in ["tcl8.6", "tcl8.4", "f5-irules"] {
            for body in [
                "set out [list {a}{b} [set $n 1]]",
                "set out [list {*}$n [set $n 1]]",
                "set out [concat {a}{b} {*}$n [set $n 1]]",
            ] {
                let b = barrier_for_dialect(
                    &format!("proc f {{n}} {{ {body}; return $out }}\n"),
                    tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
                );
                assert!(b.writes, "{dialect}: `{body}` hides a dynamic write");
            }
        }
    }

    /// The discriminating case, and the reason the config is threaded at all:
    /// a `{*}` welded to a braced name.  Under **tcl8.4** there is no
    /// expansion, so the word is the computed name `*$n` and the `[…]` holds a
    /// dynamic write; read under the default (8.5+) grammar the very same text
    /// is an expansion marker plus the brace-literal name `{$n}`, which is
    /// *static* — so a barrier computed from a differently-configured
    /// tokenisation reports "no dynamic write" for a script that has one, and
    /// SCCP then propagates constants across it.
    #[test]
    fn an_84_expansionless_name_word_is_still_a_dynamic_write() {
        let b = barrier_for_dialect(
            "proc f {n} { set out [list [set {*}{$n} 1]]; return $out }\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
        );
        assert!(
            b.writes,
            "`{{*}}{{$n}}` names `*$n` under 8.4 — a computed name; got {b:?}",
        );
    }

    /// TN control: a brace-literal name is static under every dialect, so the
    /// dialect threading cannot be over-applied into blanket blindness.
    #[test]
    fn a_literal_name_stays_clear_under_every_dialect() {
        for dialect in ["tcl8.6", "tcl8.4", "f5-irules"] {
            let b = barrier_for_dialect(
                "proc f {} { set {$n} 1; return ok }\n",
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(b.is_clear(), "{dialect}: got {b:?}");
        }
    }

    /// The same expansionless `{*}` word as a *statement* of its own, not
    /// buried in a `[…]` the text walk re-segments.
    ///
    /// Under 8.4 / iRules `set {*}$n 1` is the literal `*` welded to `$n`: a
    /// computed name.  Specialising it to `AssignConst`, whose name is static
    /// by contract, would keep [`scan_statement`] from looking at it and leave
    /// the write barrier down — freeing the value-motion passes to move stores
    /// across a write that can land on any name.
    #[test]
    fn an_expansionless_computed_name_statement_raises_the_write_barrier() {
        let b = barrier_for_dialect(
            "proc f {n} { set {*}$n 1; return ok }\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
        );
        assert!(
            b.writes,
            "tcl8.4: `set {{*}}$n 1` names `*$n` — a computed name; got {b:?}",
        );
        // F5 reclassification (measurements §1/§3 row 6): under the fork's
        // implicit word break `{*}$n` is TWO words — the literal `*` and
        // `$n` — so there is no welded computed name here any more; the
        // genuinely computed spelling still raises the barrier.
        let b = barrier_for_dialect(
            "proc f {n} { set x$n 1; return ok }\n",
            tcl_dialect::DialectProfile::irules(),
        );
        assert!(
            b.writes,
            "f5-irules: `set x$n 1` is a computed name; got {b:?}",
        );
    }

    /// The 9.0 grammar reaches the same answer by a different path: `{*}$n`
    /// really is an expansion there, so the word is a plain `$n` substitution
    /// and `set` is not specialised at all.  Pinned so the expansionless gate
    /// cannot be credited with this result, or quietly change it.
    #[test]
    fn an_expanded_computed_name_statement_still_raises_the_write_barrier() {
        for dialect in ["tcl9.0", "tcl8.6"] {
            let b = barrier_for_dialect(
                "proc f {n} { set {*}$n 1; return ok }\n",
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(
                b.writes,
                "{dialect}: expanded `{{*}}$n` write missed; got {b:?}"
            );
        }
    }

    /// TN control: a fully spelled-out `set` names one variable, so
    /// the gate must not blind a function that computes nothing.  The array
    /// element with a computed *key* is the near miss — its array is named
    /// statically, which is the line [`names_a_dynamic_variable`] draws.
    #[test]
    fn a_spelled_out_set_stays_clear_under_every_dialect() {
        for dialect in ["tcl9.0", "tcl8.6", "tcl8.4", "f5-irules"] {
            for body in ["set x 1", "set a($i) 1", "set x 1; set y $x"] {
                let b = barrier_for_dialect(
                    &format!("proc f {{i}} {{ {body}; return ok }}\n"),
                    tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
                );
                assert!(b.is_clear(), "{dialect}: `{body}` got {b:?}");
            }
        }
    }

    /// `incr $n` is a computed name, not a literal target.  Specialising it
    /// to `Statement::Incr { name: "${n}" }`, whose name is static by
    /// contract, would keep [`scan_statement`]'s `Incr` arm — which reads no
    /// word text at all — from looking at it and leave the write barrier down,
    /// freeing the value-motion passes to move stores across a write that can
    /// land on any name. Unlike the `{*}$n` shape, a bare `$n` substitutes
    /// under every grammar, so all four dialects see the same computed name.
    #[test]
    fn incr_of_a_computed_name_raises_the_write_barrier() {
        for dialect in ["tcl8.4", "f5-irules", "tcl8.6", "tcl9.0"] {
            let b = barrier_for_dialect(
                "proc f {n} { incr $n; return ok }\n",
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(
                b.writes,
                "{dialect}: `incr $n` names `$n` — a computed name; got {b:?}",
            );
        }
    }

    /// TN control: a fully spelled-out `incr` names one variable,
    /// and a computed array *element* (`incr a($i)`) is not a computed
    /// *name* — the array is named statically, the same line
    /// [`names_a_dynamic_variable`] draws for `set` — so neither shape may
    /// blind a function that computes nothing.
    #[test]
    fn a_spelled_out_incr_stays_clear_under_every_dialect() {
        for dialect in ["tcl9.0", "tcl8.6", "tcl8.4", "f5-irules"] {
            for body in ["incr x", "incr a($i)", "incr x 1"] {
                let b = barrier_for_dialect(
                    &format!("proc f {{i}} {{ set x 0; {body}; return ok }}\n"),
                    tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
                );
                assert!(b.is_clear(), "{dialect}: `{body}` got {b:?}");
            }
        }
    }

    /// The bracket-depth cap protects the native stack, but it
    /// cannot certify that the unread suffix has no dynamic variable access.
    /// The source mutation is deliberately under the cap boundary: replacing
    /// the dynamic `set $name` with a literal `set x` must not make a bounded
    /// scan claim either source is fully known.
    #[test]
    fn bracket_depth_exhaustion_fails_closed_for_dynamic_name_facts() {
        let nest = |leaf: &str| {
            let mut text = leaf.to_owned();
            for _ in 0..=MAX_BRACKET_TEXT_DEPTH.0 {
                text = format!("[list {text}]");
            }
            text
        };
        let dynamic = barrier_for(&format!(
            "proc f {{name}} {{ set sink {}; return ok }}\n",
            nest("[set $name 2]")
        ));
        let literal = barrier_for(&format!(
            "proc f {{}} {{ set sink {}; return ok }}\n",
            nest("[set x 2]")
        ));
        assert_eq!(dynamic, DynamicNameBarrier::OPAQUE_SCRIPT, "{dynamic:?}");
        assert_eq!(literal, DynamicNameBarrier::OPAQUE_SCRIPT, "{literal:?}");
    }
}
