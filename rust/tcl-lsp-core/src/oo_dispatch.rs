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

//! `TclOO` dispatch resolution shared by go-to-definition, hover, and
//! find-references.
//!
//! One walk answers "which implementation does this `$obj m` / `my m` call
//! reach?" for all three.  Answering it per provider drifts: a full
//! method-resolution order (superclasses *and* mixins, C-faithfully) in one,
//! a lookup on the receiver's own class in the others.  The result is that a
//! method reached through a `mixin` or a `superclass` had working
//! go-to-definition but no hover and no references at the identical cursor
//! position.
//!
//! This module owns **one** walk — [`method_dispatch_provider`] — and the
//! three features are thin renderings of its answer, so they cannot drift
//! apart again. The walk is a single pass over the class's already-computed
//! linearisation: `O(chain length)`, no fixpoint.
//!
//! It also owns the `TclOO` **frame** classifier ([`OoFrame`]), the
//! LSP-side half of the scoping rule for the `oo::Helpers` family.

use tcl_compiler::analyser::class_hierarchy::{CONSTRUCTOR_MEMBER, class_member_def};
use tcl_compiler::analyser::{AnalysisResult, MethodDef};
use tcl_registry::CommandRegistry;

use crate::definition::MethodBucket;

/// What kind of `TclOO` frame a cursor sits in — the LSP-side half of the
/// `oo::Helpers` scoping rule, and the one place the question is asked.
///
/// Two facts, because real Tcl keeps them apart:
///
/// * `resolves` — the frame's namespace path reaches `::oo::Helpers` (and
///   the object's own namespace, home of `my`), so the family's bare
///   spellings **resolve** here.
/// * `method` — the frame is a real **method invocation**, so they are also
///   **callable**.
///
/// They differ in exactly one place: a Tcl 9 class-level `initialise` /
/// `initialize` body. tclsh 9.0.4, inside
/// `oo::class create ::P { initialize { … } }`:
///
/// ```text
/// ns=::oo::Obj20  path=::oo::Helpers ::oo
/// link:  which='::oo::Helpers::link'  call -> link may only be called from inside a method
/// self:  which='::oo::Helpers::self'  call -> self may only be called from inside a method
/// my:    which='::oo::Obj20::my'      call -> OK  (`my new` returns ::oo::Obj22)
/// ```
///
/// So `W123` — "is this an unknown command" — keys on `resolves` and stays
/// in the analyser, while completion and hover ask [`Self::admits`], which
/// keys on callability. Which commands need which is registry data
/// (`Traits::TCLOO_METHOD_CONTEXT` / `Traits::TCLOO_REQUIRES_METHOD_FRAME`),
/// never a name list on this side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OoFrame {
    /// The bare `oo::Helpers` family resolves at this offset.
    pub(crate) resolves: bool,
    /// This offset is inside a real method invocation, so the family is
    /// callable and not merely resolvable.
    pub(crate) method: bool,
}

impl OoFrame {
    /// Classify the frame containing `byte_offset`.
    ///
    /// Both halves come from the analyser's own scope walk
    /// (`innermost_scope_reaches_oo_helpers` /
    /// `innermost_scope_is_oo_method_frame`), which share one descent, so
    /// hover, completion, and the W123 emitter cannot disagree about which
    /// scope is innermost.
    #[must_use]
    pub(crate) fn at(analysis: &AnalysisResult, byte_offset: u32) -> Self {
        Self {
            resolves: tcl_compiler::analyser::innermost_scope_reaches_oo_helpers(
                &analysis.global_scope,
                byte_offset,
            ),
            method: tcl_compiler::analyser::innermost_scope_is_oo_method_frame(
                &analysis.global_scope,
                byte_offset,
            ),
        }
    }

    /// Whether a consumer that offers commands to the user (completion,
    /// hover) may offer `name` in this frame.
    ///
    /// `true` for everything the registry does not scope at all. A scoped
    /// word needs the frame to resolve it, plus — when the registry says the
    /// word needs a real method invocation — a method frame. `my` is the one
    /// family member that does not, because it is the object's own dispatch
    /// command rather than an `::oo::Helpers` member and a class is an
    /// object, so `my new` in an `initialize` body genuinely works.
    #[must_use]
    pub(crate) fn admits(self, registry: &CommandRegistry, name: &str) -> bool {
        if !registry.resolves_only_in_method_context(name) {
            return true;
        }
        self.resolves && (self.method || !registry.requires_oo_method_frame(name))
    }
}

/// The **first applicable implementation** of `method` on `class_q`'s
/// `TclOO` linearisation — the entry `$obj m` / `my m` actually runs — with
/// the qualified name of the class that provides it; `external` keeps only
/// what the object's own command reaches.
///
/// The walk is owned by the compiler's
/// [`ClassHierarchy::dispatch_provider`](tcl_compiler::analyser::class_hierarchy::ClassHierarchy::dispatch_provider),
/// which the W308 visibility check reads too, so navigation and the
/// diagnostic cannot disagree about which implementation a call reaches.
/// `None` is a definitive "no implementation is callable here".
#[must_use]
pub(crate) fn method_dispatch_provider<'a>(
    analysis: &'a AnalysisResult,
    class_q: &str,
    method: &str,
    external: bool,
    bucket: MethodBucket,
) -> Option<(&'a str, &'a MethodDef)> {
    analysis
        .class_hierarchy()
        .dispatch_provider(class_q, method, external, bucket)
}

/// The class member that a call runs.
pub(crate) struct CalledMember<'a> {
    /// The class that provides the member, or `None` for a method that
    /// `oo::objdefine` gave to one object.
    pub(crate) provider: Option<&'a str>,
    pub(crate) def: &'a MethodDef,
    /// How many of the call's arguments come before the member's own: the
    /// method name, or the words of `C create NAME`.
    pub(crate) leading_args: usize,
}

/// Where a call is written.
#[derive(Clone, Copy)]
pub(crate) struct CallSite<'a> {
    pub(crate) source: &'a str,
    pub(crate) line: u32,
    pub(crate) character: u32,
    pub(crate) offset: u32,
}

/// The member that the call `head args…` runs: a method of an object or
/// class, the constructor that `C new` runs, or the next implementation that
/// `next` and `nextto` run. `None` when `head` is no such call, or when the
/// member is not known.
pub(crate) fn called_member<'a>(
    analysis: &'a AnalysisResult,
    head: &str,
    args: &[String],
    site: CallSite<'_>,
) -> Option<CalledMember<'a>> {
    use crate::definition as def;
    let profile = crate::profile_for_dialect(&analysis.dialect);
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    let first = args.first().map(String::as_str);
    let member = |(provider, def), leading_args| CalledMember {
        provider: Some(provider),
        def,
        leading_args,
    };
    if def::is_next_chain_keyword_in(profile, head) {
        let names_target = def::next_chain_names_a_target_in(profile, head);
        let target = if names_target { Some(first?) } else { None };
        return def::next_member(analysis, site.source, site.offset, target)
            .map(|found| member(found, usize::from(names_target)));
    }
    let method = first?;
    if def::is_self_dispatch_keyword(head) || def::is_self_receiver_call(head, config) {
        let (class_q, bucket) = def::self_dispatch_class_at(analysis, site.source, site.offset)?;
        return method_dispatch_provider(analysis, class_q, method, false, bucket)
            .map(|found| member(found, 1));
    }
    let (receiver, is_dollar) = if head.starts_with('$') {
        (tcl_syntax::naming::var_reference(head), true)
    } else {
        (head, false)
    };
    if let Some(record) = def::object_method_record_at(
        analysis,
        site.source,
        receiver,
        method,
        site.line,
        site.character,
    ) {
        return Some(CalledMember {
            provider: None,
            def: &record.def,
            leading_args: 1,
        });
    }
    let class_object = def::class_object_receiver_class(analysis, head, site.offset);
    let (class_q, bucket) = match &class_object {
        Some(class) => (class, MethodBucket::Class),
        None => def::receiver_class_and_bucket_at(analysis, receiver, is_dollar, site.offset)?,
    };
    if let Some(found) = method_dispatch_provider(analysis, class_q, method, true, bucket) {
        return Some(member(found, 1));
    }
    if bucket == MethodBucket::Instance {
        return None;
    }
    let registry = crate::registry_for_dialect_profile(profile);
    let made = analysis.class_manufacturer_method(registry, class_q, method)?;
    let provider = analysis
        .class_hierarchy()
        .constructor_provider(class_q, site.source)?;
    let class = analysis.all_classes.get(provider)?;
    let constructor = class_member_def(class, CONSTRUCTOR_MEMBER)?;
    let found = (class.qualified_name.as_str(), constructor);
    Some(member(found, usize::from(made.constructor_args_from)))
}
