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

//! A method's override family grouped by declaring document.

use super::super::documents::DocumentSourceResult;
use super::super::{Backend, DocumentState};
use super::consumer_scans::instances_run_class_method;
use super::{FamilyClasses, FamilySpanScan, MethodFamily};
use std::sync::Arc;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_edit::rename as core_rename;
use tcl_ide_names::receiver_identity::ConstructedReceiver;
use tcl_ide_nav::references as core_references;
use tcl_ide_workspace::workspace_index as core_workspace_index;
use tower_lsp_server::ls_types::{Position, Uri};

/// Which span set a **definer** in this document contributes — the one place
/// the two cross-file legs differ.
#[derive(Clone, Copy)]
pub(super) enum DefinerSpans<'a> {
    /// Everything renaming the member must rewrite, declaration included.
    Rename,
    /// Everything Find All References reports for `seed_class`'s copy, with the
    /// declaration included only when the client asked for it.
    References {
        include_declaration: bool,
        seed_class: &'a str,
        /// See [`MethodFamily::next_reaches_seed`].
        next_reaches_seed: &'a std::collections::HashSet<String>,
    },
}

/// Every span one document contributes to a method family: its **definers'**
/// own set (per `definer_spans`) followed by its pure **inheritors'** call
/// sites, in the order the classes were given.
///
/// Shared by the cross-file references and rename passes so the two cannot
/// disagree about what a document contributes, and so the receiver-scoped
/// `[self]`-capture permission is read the same way on both.
pub(super) fn family_spans_in_document(
    scan: FamilySpanScan<'_>,
    definers: &[String],
    inheritors: &[String],
    definer_spans: DefinerSpans<'_>,
) -> Vec<tcl_lexer::Span> {
    let mut all: Vec<tcl_lexer::Span> = Vec::new();
    for cq in definers {
        match definer_spans {
            DefinerSpans::Rename => all.extend(core_rename::method_spans_in_document(
                scan.source,
                scan.profile,
                scan.analysis,
                cq,
                scan.method,
                scan.is_classmethod,
            )),
            DefinerSpans::References {
                include_declaration,
                seed_class,
                next_reaches_seed,
            } => all.extend(definer_reference_spans(
                scan,
                cq,
                include_declaration,
                seed_class,
                next_reaches_seed,
            )),
        }
    }
    for cq in inheritors {
        all.extend(core_rename::inherited_method_spans_in_document(
            scan.source,
            scan.profile,
            scan.analysis,
            cq,
            scan.method,
            scan.is_classmethod,
            core_references::InheritedReceiverFacts {
                extra_classmethod_cmd_names: scan.classmethod_cmd_names,
                external_callback_allowed: scan.external_receivers.contains(cq),
            },
        ));
    }
    all
}

/// `analysis` read by name, where its profile would otherwise need a proof.
pub(super) fn named_view(analysis: Arc<AnalysisResult>) -> Arc<AnalysisResult> {
    if analysis.allows_lexical_declaration_advice() {
        analysis
    } else {
        Arc::new(analysis.for_name_advice())
    }
}

/// What definer `cq` contributes to references to `seed_class`'s copy: its call
/// sites, and those of its `next` / `nextto` commands that reach the seed.
fn definer_reference_spans(
    scan: FamilySpanScan<'_>,
    cq: &str,
    include_declaration: bool,
    seed_class: &str,
    next_reaches_seed: &std::collections::HashSet<String>,
) -> Vec<tcl_lexer::Span> {
    let is_seed = cq == seed_class;
    let mut spans = core_references::method_reference_spans_in_document(
        scan.source,
        scan.profile,
        scan.analysis,
        cq,
        scan.method,
        include_declaration && is_seed,
        scan.is_classmethod,
    );
    if is_seed {
        return spans;
    }
    // A `next` that reaches another family member refers to that member.
    let to_other = core_references::method_next_dispatch_spans(
        scan.analysis,
        scan.source,
        cq,
        scan.method,
        scan.is_classmethod,
    );
    spans.retain(|span| !to_other.contains(span));
    spans.extend(
        core_references::own_next_dispatch_sites(
            scan.analysis,
            scan.source,
            cq,
            scan.method,
            scan.is_classmethod,
        )
        .into_iter()
        .filter(|(_, target)| match target {
            None => next_reaches_seed.contains(cq),
            // The document may not know the class, so compare global forms.
            Some(target) => {
                tcl_syntax::naming::without_leading_colons(target)
                    == tcl_syntax::naming::without_leading_colons(seed_class)
            }
        })
        .map(|(span, _)| span),
    );
    spans
}

impl Backend {
    /// Resolve the `TclOO` method `(class, name, access)` under the cursor.
    /// Tries the cached (single-file) analysis first; if that finds nothing
    /// — the common pure-consumer case where `$obj`'s class is defined in
    /// another file and so is invisible to the file-local instance
    /// inference — retries against an analysis carrying the workspace
    /// class oracle.
    /// [`Self::resolve_method_target`] without the access context — the shape
    /// the rename entry points want.
    ///
    /// Rename and Find-All-References must resolve the cursor through the
    /// *same* tiers go-to-definition does, or a class-side call in a pure
    /// consumer file navigates but cannot be renamed.
    pub(in super::super) async fn resolve_method_rename_target(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
    ) -> DocumentSourceResult<Option<(String, String, bool)>> {
        Ok(self
            .resolve_method_target(
                uri,
                &doc.text,
                tcl_registry::model::ingress::profile_for_dialect(&doc.dialect),
                analysis,
                pos,
            )
            .await?
            .map(|(class_q, method, is_classmethod, _access)| (class_q, method, is_classmethod)))
    }

    /// The method the word at `pos` names. A call on an instance that runs a
    /// class method names the class method.
    pub(in super::super) async fn resolve_method_target(
        &self,
        uri: &Uri,
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
        analysis: &AnalysisResult,
        pos: Position,
    ) -> DocumentSourceResult<Option<(String, String, bool, core_workspace_index::MethodAccess)>>
    {
        let target = self
            .written_method_target(uri, source, dialect, analysis, pos)
            .await?;
        let Some((class, method, false, access)) = target else {
            return Ok(target);
        };
        let cursor =
            tcl_lsp_session::positions::line_col_to_byte_offset(source, pos.line, pos.character)
                .and_then(|offset| u32::try_from(offset).ok());
        let declares = cursor.is_some_and(|cursor| {
            (analysis.all_classes.values())
                .filter_map(|class| class.methods.get(&method))
                .any(|own| own.name_span.start() <= cursor && cursor <= own.name_span.end())
        });
        let index = self.session.workspace.workspace_index.read().await;
        let shared = !declares && instances_run_class_method(&index, &class, &method);
        Ok(Some((class, method, shared, access)))
    }

    async fn written_method_target(
        &self,
        uri: &Uri,
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
        analysis: &AnalysisResult,
        pos: Position,
    ) -> DocumentSourceResult<Option<(String, String, bool, core_workspace_index::MethodAccess)>>
    {
        match self
            .constructed_receiver_at((source, dialect), analysis, pos)
            .await
        {
            Some((method, ConstructedReceiver::Instance(class))) => {
                let access = core_workspace_index::MethodAccess::External;
                return Ok(Some((class, method, false, access)));
            }
            Some((_, ConstructedReceiver::Computed)) => return Ok(None),
            Some((_, ConstructedReceiver::Unknown)) | None => {}
        }
        if let Some(target) =
            core_rename::method_target_with_access(source, pos.line, pos.character, analysis)
        {
            return Ok(Some(target));
        }
        let oracle = self
            .analyse_with_workspace_classes(uri, source, dialect)
            .await?;
        let oracle = if analysis.is_name_advice() {
            named_view(oracle)
        } else {
            oracle
        };
        // Last tier: the workspace index itself.  The oracle reanalysis above
        // widens *instance* inference (it supplies class names, so `[Cls new]`
        // types `$obj`), but a bare `ClassName member` needs the class's
        // class-side member table, which no reanalysis of *this* document can
        // produce — a pure consumer never mentions the class's body.  Handing
        // the index in lets the classmethod arm ask the one tier that knows.
        let target = {
            let index = self.session.workspace.workspace_index.read().await;
            core_rename::method_target_with_access_in_workspace(
                source,
                pos.line,
                pos.character,
                &oracle,
                Some((&index, uri.as_str())),
            )
        };
        if target.is_some() {
            return Ok(target);
        }
        Ok(self
            .workspace_method_at((source, dialect), analysis, pos)
            .await)
    }

    /// Whether `method` is a `classmethod` on any of `definers`, and — if
    /// so — the fully `::`-qualified name of every class in
    /// `definers`/`inheritors` whose own command dispatches it
    /// (`Factory make`).
    ///
    /// **Qualified names only.**  The core scanner resolves each written head
    /// against the call site's own lexical namespace and compares the winner
    /// against these names, so handing it simple names too would re-introduce
    /// exactly the namespace-blind text match this avoids: with a
    /// `Factory` in `::a` and another in `::b`, a bare `Factory make` inside
    /// `namespace eval ::b` must be attributed to `::b::Factory` alone.
    ///
    /// A `classmethod` dispatches on the *class's own* command, never on an
    /// instance, so the same-document analyser can only widen its dispatch
    /// scan to bare `ClassName method` calls when the querying document's own
    /// `all_classes` has the defining `ClassDef` (with its `class_methods`
    /// populated) — true for a document that declares or `oo::define`-extends
    /// the class, false for a document that only *inherits* it (a pure
    /// subclass-only file) or only *consumes* it (`Factory make` with no
    /// class mention at all).  For those two cases, the workspace index's
    /// per-method `kind` (`"method"` / `"classmethod"` / `"forward"` —
    /// [`core_workspace_index::WorkspaceMethod::kind`]) is the centralised
    /// answer instead of guessing from the command name, exactly as the
    /// same-document path reads `ClassDef::class_methods` locally.
    ///
    /// A stock-`TclOO` `self method` is **not** inherited: it lives on the
    /// class object that declared it, and a subclass's own class command
    /// never reaches it (`Gadget make` against a parent's `self method make`
    /// errors `unknown method "make": must be create, destroy or new` under
    /// tclsh 8.6 and 9.0.4).  `ooutil`'s `classmethod` keyword does
    /// propagate.  Both share the `"classmethod"` receiver kind, so the
    /// inheritors are folded in only when an indexed definer declares a
    /// genuinely inheritable copy — otherwise a rename would rewrite a
    /// subclass consumer's `Gadget make`, which never called the renamed
    /// member at all.
    pub(in super::super) fn classmethod_dispatch_names(
        definers: &[&core_workspace_index::WorkspaceClass],
        inheritors: &[&core_workspace_index::WorkspaceClass],
        method: &str,
        is_classmethod: bool,
        _dialect: &'static tcl_dialect::DialectProfile,
    ) -> Vec<String> {
        // `is_classmethod` is the caller's already-resolved fact (from the
        // cursor, or the caller's own test fixture) about which of a
        // possibly-same-named `method` / `classmethod` pair is meant — not
        // re-derived from workspace membership, which can't disambiguate
        // when a class legally defines both.
        if !is_classmethod {
            return Vec::new();
        }
        // An `itcl` class procedure is the command `Class::name`, never a word
        // after the class command.
        let dispatches = |class: &core_workspace_index::WorkspaceClass| {
            class
                .definer_profile()
                .is_some_and(|profile| !profile.class_procedures_are_qualified())
        };
        let mut declarations = definers
            .iter()
            .filter_map(|class| class.class_method(method).map(|own| (class, own)))
            .peekable();
        // No indexed declaration at all (a class not yet indexed) keeps the
        // inheritors — the exclusion needs positive knowledge that every
        // declaration is a `self method`.
        let undeclared = declarations.peek().is_none();
        let inheritable =
            undeclared || declarations.any(|(class, own)| !own.is_self_method && dispatches(class));
        definers
            .iter()
            .filter(|class| undeclared || class.class_method(method).is_some())
            .chain(inheritors.iter().filter(|_| inheritable))
            .filter(|class| dispatches(class))
            .map(|wc| wc.qualified_name.clone())
            .collect()
    }

    /// The override-family classes of `(seed_class, method)` grouped by the
    /// document that declares them: per URI, the **definers** (whose
    /// declaration + call sites participate) and the pure **inheritors**
    /// (whose `my method` / `$obj method` sites participate, but which
    /// declare no copy of the method).  A document may contribute either or
    /// both.  Sorted by URI so the visit order — and so the order sites are
    /// emitted in — never rides on hash iteration order.
    ///
    /// `classmethod_cmd_names`: see [`Self::classmethod_dispatch_names`] — a
    /// pure-inheritor document's own `all_classes` never lists the definer's
    /// `class_methods`, so it cannot tell a classmethod's bare dispatch heads
    /// apart from any other bare word without this.
    ///
    /// Shared by rename ([`Self::cross_file_method_rename`]) and references
    /// ([`Self::cross_file_method_references`]) so the two resolve the same
    /// family from the same index read.
    pub(super) async fn method_family_by_document(
        &self,
        dialect: &'static tcl_dialect::DialectProfile,
        seed_class: &str,
        method: &str,
        is_classmethod: bool,
    ) -> MethodFamily {
        let index = self.session.workspace.workspace_index.read().await;
        let definers = index.method_override_family(seed_class, method);
        let inheritors = index.method_inheritor_classes(seed_class, method);
        let classmethod_cmd_names = Self::classmethod_dispatch_names(
            &definers,
            &inheritors,
            method,
            is_classmethod,
            dialect,
        );
        let mut by_uri: std::collections::BTreeMap<String, FamilyClasses> =
            std::collections::BTreeMap::new();
        for wc in definers {
            by_uri
                .entry(wc.uri.clone())
                .or_default()
                .definers
                .push(wc.qualified_name.clone());
        }
        for wc in inheritors {
            by_uri
                .entry(wc.uri.clone())
                .or_default()
                .inheritors
                .push(wc.qualified_name.clone());
        }
        for classes in by_uri.values_mut() {
            classes.definers.sort();
            classes.definers.dedup();
            classes.inheritors.sort();
            classes.inheritors.dedup();
        }
        // The family a receiver's capture may join is the set of definers
        // this pass is about; a receiver whose external dispatch lands
        // elsewhere is dispatching a different member.
        let definer_names: Vec<&str> = by_uri
            .values()
            .flat_map(|classes| classes.definers.iter().map(String::as_str))
            .collect();
        let external_callback_receivers = index.external_dispatch_receivers(
            by_uri
                .values()
                .flat_map(|classes| classes.inheritors.iter().map(String::as_str)),
            &definer_names,
            method,
            is_classmethod,
        );
        let next_reaches_seed = definer_names
            .iter()
            .filter(|cq| {
                let access = core_workspace_index::MethodAccess::Internal;
                let chain = if is_classmethod {
                    index.class_method_dispatch_chain(cq, method, access)
                } else {
                    index.method_dispatch_chain(cq, method, access)
                };
                chain
                    .iter()
                    .position(|class| class.qualified_name == **cq)
                    .and_then(|at| chain.get(at + 1))
                    .is_some_and(|next| next.qualified_name == seed_class)
            })
            .map(|cq| (*cq).to_owned())
            .collect();
        drop(index);
        MethodFamily {
            next_reaches_seed,
            by_uri: by_uri.into_iter().collect(),
            classmethod_cmd_names,
            external_callback_receivers,
        }
    }
}
