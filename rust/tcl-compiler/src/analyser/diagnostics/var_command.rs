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

//! Variable-as-command and `TclOO` method-dispatch checks (the
//! cross-function post-pass).
//!
//! Resolves `$var`-as-command call sites collected during the walk: a
//! non-literal command word that cannot be proved safe (W307), an
//! unknown method invoked on an object whose class is known (W308), using
//! MRO-aware method resolution over the class hierarchy with the usual
//! suppression paths (inherited `unknown` handler, external superclass,
//! `oo::objdefine` per-instance methods), and a dispatch with no method
//! word at all on a known `TclOO` object (E001 — see
//! [`Analyser::e001_for_bare_object_dispatch`]). Tracks the object types
//! produced by constructors and factory procedures so a later `$obj
//! badMethod` resolves against the right class, and resolves
//! partially-interpolated command heads that fold to a finite
//! known-command set (W123 suppression).

use std::collections::{HashMap, HashSet};
use tcl_core_types::DiagCode;

pub(in crate::analyser) use unseen_definitions::ComputedDefinition;
use unseen_definitions::Receivers;

mod class_object;
mod foreign_classes;
mod helpers;
mod method_result;
mod properties;
mod registry_class;
mod self_arity;
mod unseen_changes;
mod unseen_definitions;
mod visibility;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::analyser::indirection;
use crate::analyser::state::Analyser;
use crate::analyser::state::ReceiverKind;
use crate::analyser::types::{ObjectMemberState, Severity};

/// The command inside a recorded `[…]` head, brackets and padding removed.
fn substitution_inner(cmd_text: &str) -> &str {
    let text = cmd_text.trim();
    text.strip_prefix('[')
        .and_then(|w| w.strip_suffix(']'))
        .map_or(text, str::trim)
}

/// The shape of a method call [`Analyser::method_arity_diagnostic`] checks:
/// how the receiver is written in the message (`o`, `my`, `[self]`), the
/// word count after it (the method word included) and the span to anchor on.
#[derive(Clone, Copy)]
struct MethodCall<'a> {
    receiver: &'a str,
    argc: usize,
    cmd_span: tcl_lexer::Span,
}

impl<'a> MethodCall<'a> {
    /// A `$o m …` / `NAME m …` / `my m …` site, its receiver written as the
    /// recorded head.
    fn of_site(site: &'a crate::analyser::state::VarCommandSite) -> Self {
        Self {
            receiver: &site.var_name,
            argc: site.argc,
            cmd_span: site.cmd_span,
        }
    }
}

/// Dispatch reach and source anchors consumed together when W308 is built.
#[derive(Clone, Copy)]
struct W308DiagnosticSite {
    reach: tcl_registry::definer::MethodReach,
    receiver: ReceiverKind,
    method_span: Option<tcl_lexer::Span>,
    cmd_span: tcl_lexer::Span,
}

impl From<&super::state::VarCommandSite> for W308DiagnosticSite {
    fn from(site: &super::state::VarCommandSite) -> Self {
        Self {
            reach: site.receiver.method_reach(),
            receiver: site.receiver.receiver_kind(),
            method_span: site.method_span,
            cmd_span: site.cmd_span,
        }
    }
}

/// The "known command name" sets for the W307 non-literal-command check:
/// registry command names, user proc qualified names, their simple-name tails,
/// and class simple-name tails.
struct W307KnownNames {
    cmds: HashSet<String>,
    /// Qualified proc name → establishing offset: the offset lets
    /// `is_known_command` check each candidate is still live — not
    /// renamed/deleted away with no later re-establishment — at the dispatch
    /// site via `fact_live_for_call`.
    procs: HashMap<String, u32>,
    /// Bare tail → `(qualified_name, establishing_offset)` pairs — a tail
    /// may match several qualified procs across namespaces.
    proc_by_tail: HashMap<String, Vec<(String, u32)>>,
    /// [`Self::proc_by_tail`]'s twin for classes.
    class_by_tail: HashMap<String, Vec<(String, u32)>>,
}

/// All the borrowed analysis data the W307 per-site suppression decision
/// reads, bundled so [`Analyser::w307_site_suppressed`] takes one context
/// argument instead of a dozen.
struct W307Ctx<'a> {
    known: &'a W307KnownNames,
    all_constsets: &'a std::collections::HashMap<String, HashSet<String>>,
    func_ranges: &'a [(String, u32, u32)],
    fu_by_qname: &'a std::collections::HashMap<String, &'a crate::compilation_unit::FunctionUnit>,
    factory_object_ranges: &'a [(u32, u32, HashSet<String>)],
    snit_var_ranges: &'a [(u32, u32, &'a Vec<String>)],
    proc_body_ranges: &'a [(u32, u32, String, HashSet<String>)],
    dispatch_counts: &'a FxHashMap<(String, String), usize>,
    tainted_by_scope: &'a FxHashMap<String, HashSet<String>>,
}

impl Analyser {
    /// True when `my <method>` / `self <method>` dispatched at `site_offset`
    /// resolves to a method in the enclosing class whose body is a simple
    /// `return <literal>` — i.e. it returns a plain string, not an object
    /// handle.  The enclosing class is the one whose `body_span` contains the
    /// dispatch offset; the method is looked up in its `methods` /
    /// `class_methods`.  A literal return is `return <word>` on a single line
    /// with no command substitution (`[`) or variable interpolation (`$`) in
    /// the returned word.
    fn oo_self_method_returns_literal(&self, site_offset: u32, method_name: &str) -> bool {
        let Some(class_def) = self.enclosing_class_at_offset(site_offset) else {
            return false;
        };
        let Some(md) = class_def
            .methods
            .get(method_name)
            .or_else(|| class_def.class_methods.get(method_name))
        else {
            // Enclosing class found but no such method — stay conservative
            // (treat as object-returning).
            return false;
        };
        let start = md.body_span.start() as usize;
        let end = (md.body_span.end() as usize).min(self.source.len());
        if start >= end {
            return false;
        }
        let Some(mut bt) = Analyser::source_slice(&self.source, start, end).map(str::trim) else {
            return false;
        };
        // Strip one layer of surrounding braces.
        if let Some(inner) = bt.strip_prefix('{') {
            bt = inner.trim_end();
            bt = bt.strip_suffix('}').unwrap_or(bt).trim();
        }
        // Simple `return <literal>` — single statement, no substitutions.
        if bt.contains('\n') || bt.contains(';') {
            return false;
        }
        let Some(ret_arg) = bt.strip_prefix("return ") else {
            return false;
        };
        let ret_arg = ret_arg.trim();
        !ret_arg.is_empty() && !ret_arg.contains('[') && !ret_arg.contains('$')
    }

    /// The `ClassDef` whose body contains `offset` — the enclosing `TclOO`
    /// class for a call site inside a method body, if any. Naive
    /// first-match over [`AnalysisResult::all_classes`] (class bodies don't
    /// nest in practice); shared by [`Self::oo_self_method_returns_literal`]
    /// and the `[self]`/`[self object]` self-receiver W308 check, so the two
    /// "what class is this dispatch inside" answers
    /// cannot drift apart.
    fn enclosing_class_at_offset(&self, offset: u32) -> Option<&super::types::ClassDef> {
        self.result.all_classes.values().find(|class_def| {
            let body = class_def.body_span;
            body.start() <= offset && offset <= body.end()
        })
    }

    /// Harvest `set x [Cls new]` / `set x [Cls create name]` where `Cls` is a
    /// known `TclOO` class: `x` then holds an Object of class `Cls`, so a later
    /// `$x method` dispatch resolves through the W308 method check instead of
    /// firing W307.  The type lattice doesn't model the constructor return
    /// type for a var assignment yet (the cmd-site path recognises the
    /// bare-class `new`/`create` pattern directly), so mirror that recognition
    /// here for the var-assignment shape.
    fn harvest_constructor_object_types(
        &self,
        cu: &crate::compilation_unit::CompilationUnit,
    ) -> Vec<(String, tcl_lexer::Span, String)> {
        use crate::ir::Statement;
        let mut found = Vec::new();
        let units = std::iter::once(&cu.top_level).chain(cu.procedures.values());
        for fu in units {
            for block in fu.cfg.blocks.values() {
                for stmt in &block.statements {
                    let Statement::AssignValue {
                        name,
                        value,
                        span,
                        tokens,
                        ..
                    } = stmt
                    else {
                        continue;
                    };
                    let trimmed = value.trim();
                    let mut class_qn = None;
                    if let Some((head, args)) =
                        crate::value_shapes::parse_command_substitution_with_config(
                            trimmed,
                            self.lexer_config(),
                        )
                        && let Some(manufacturer_word) = args.first()
                    {
                        // The constructor call must still be live at this
                        // assignment — a dead class fails the call, so `x`
                        // is never assigned an object.
                        let qn = self.canonicalise_class_name(&head);
                        let off = span.start();
                        if self.class_live_for_call(&qn, off)
                            || self.class_live_for_call(&head, off)
                        {
                            if self.class_command_constructs_with(&qn, manufacturer_word) {
                                class_qn = Some(qn);
                            }
                        } else {
                            // The head may reach a live class through a
                            // `rename` or `interp alias` — `rename Dog Cat`
                            // then `set d [Cat new]` types `d` as `::Dog`.
                            // Resolved to the *canonical*
                            // name so the `ClassDef` / method lookup keys.
                            class_qn =
                                self.class_reachable_by_indirection(&head, off)
                                    .filter(|reached| {
                                        self.class_command_constructs_with(
                                            reached,
                                            manufacturer_word,
                                        )
                                    });
                        }
                    }
                    // The constructor's class head is a `$var` reference
                    // rather than a literal bareword:
                    // defer to the same flow-sensitive resolution
                    // `instance_classes` uses, so the type lattice agrees
                    // with hover/definition on the same dispatch.
                    if class_qn.is_none() {
                        class_qn = self.harvest_indirect_constructor_class(
                            cu,
                            fu,
                            trimmed,
                            tokens.as_ref(),
                        );
                    }
                    if let Some(class_qn) = class_qn {
                        found.push((name.clone(), *span, class_qn));
                    }
                }
            }
        }
        found
    }

    /// The `$class`-headed indirection counterpart of the literal-bareword
    /// check above: resolves the class variable's
    /// constant contributors via the flow-sensitive value model — the same
    /// `class_var_head_constructor_subst` shape-parse
    /// [`Analyser::record_pending_instance_class_site`] uses for
    /// `instance_classes` — so the SSA type-lattice (W307/W308) agrees with
    /// hover/definition on the exact same `$var`-headed constructor
    /// dispatch. Abstains (`None`) on anything unprovable or genuinely
    /// (branch-)ambiguous, the same soundness bar as that sibling settle
    /// path.
    fn harvest_indirect_constructor_class(
        &self,
        cu: &crate::compilation_unit::CompilationUnit,
        fu: &crate::compilation_unit::FunctionUnit,
        value: &str,
        tokens: Option<&crate::ir::CommandTokens>,
    ) -> Option<String> {
        let (class_var, manufacturer_word, offset) =
            super::super::commands::class_var_head_constructor_subst(value, self.lexer_config())?;
        if cu.ir_module.has_dynamic_variable_trace
            || cu.ir_module.traced_variables.contains(&class_var)
        {
            return None;
        }
        let value_start = tokens?.argv.get(2)?.start();
        let contributors = crate::value_provenance::const_contributors(
            fu,
            value_start + offset,
            &class_var,
            self.lexer_config(),
        )?;
        let mut resolved: Option<String> = None;
        for c in &contributors {
            let v = c.value.trim();
            if v.is_empty() || crate::naming::is_dynamic_word(v) {
                return None;
            }
            let qn = self.canonicalise_class_name(v);
            let known = if self.result.all_classes.contains_key(&qn) {
                qn
            } else if self.result.all_classes.contains_key(v) {
                v.to_string()
            } else {
                return None;
            };
            if !self.class_command_constructs_with(&known, &manufacturer_word) {
                return None;
            }
            match &resolved {
                None => resolved = Some(known),
                Some(existing) if *existing != known => return None,
                Some(_) => {}
            }
        }
        resolved
    }

    /// Per-proc `(body_start, body_end, factory_local_vars)` ranges — the
    /// variables that hold an *object factory* result, so a `$var method`
    /// dispatch on them suppresses W307 (an object handle is a designed,
    /// non-literal command target, not a static error).
    ///
    /// A factory local is a `set X [head …]`
    /// where `head` is object-returning: a known `TclOO` class command, a
    /// namespaced factory (the documented tcllib `::ns::cmd` convention, minus
    /// known user procs and registry commands with a non-OBJECT return type),
    /// or another proc proven object-returning by the fixpoint.  This tracks
    /// *no* class identity — it only suppresses W307 (it never enables W308).
    /// Aggregate type-lattice object knowledge across every analysable unit
    /// (top level, procs, *and* method bodies) plus constructor-harvested
    /// types: var name → the set of `TclType::Object` class qualified names it
    /// can hold, for the W308 method-resolution check.
    ///
    /// The map itself is **unfiltered**. Deletion awareness —
    /// `type_infer.rs`'s `constructor_object_type` types `[Cls new]` straight
    /// off a "known classes" set that has none — belongs at the *emit* sites,
    /// which know the dispatch offset and can ask
    /// [`Self::class_live_for_call`]. Filtering here with
    /// `class_live_at_file_end` and dropping the type outright costs the
    /// diagnostic in both directions: a class used before a *later* deletion
    /// loses its W308 and draws a spurious W307 in its place, even though the
    /// dispatch happens while the class is still live.
    ///
    /// Oracle (tclsh8.6): `proc foo {} {
    /// set y [Dog new]; set x $y; $x fly }`, `foo`, then `rename Dog {}`
    /// fails with `unknown method "fly"` — the class is alive at the
    /// dispatch, and the trailing rename is irrelevant to it.
    fn aggregate_object_types(
        &self,
        cu: &crate::compilation_unit::CompilationUnit,
        constructed: &[(String, tcl_lexer::Span, String)],
    ) -> std::collections::HashMap<String, HashSet<String>> {
        use crate::types::TypeKind;
        let mut all_object_types: std::collections::HashMap<String, HashSet<String>> =
            std::collections::HashMap::new();
        let collect_object_types =
            |fu: &crate::compilation_unit::FunctionUnit,
             out: &mut std::collections::HashMap<String, HashSet<String>>| {
                for ((sym, _ver), tl) in fu.types.iter() {
                    if tl.kind() != TypeKind::Known {
                        continue;
                    }
                    if !matches!(tl.tcl_type(), Some(tcl_registry::TclType::Object)) {
                        continue;
                    }
                    let Some(class_name) = tl.class_name() else {
                        continue;
                    };
                    out.entry(fu.ssa.var_name(*sym).to_owned())
                        .or_default()
                        .insert(class_name.to_owned());
                }
            };
        collect_object_types(&cu.top_level, &mut all_object_types);
        for fu in cu.procedures.values() {
            collect_object_types(fu, &mut all_object_types);
        }
        // Method bodies are real analysable units (`cu.methods` carries a full
        // FunctionUnit per method). Including them lets `$var method` dispatch
        // inside a method body see object/const evidence from the same body.
        for fu in cu.methods.values() {
            collect_object_types(fu, &mut all_object_types);
        }
        // The lattice types `[C new]` from the class name alone. Where `C`'s
        // own object may answer `new`, only a site the harvest below proves
        // counts.
        if let Some(registry) = self.registry.as_deref() {
            let unproved = self.result.classes_answering_construction(registry);
            if !unproved.is_empty() {
                all_object_types.retain(|_, classes| {
                    classes.retain(|class| !unproved.contains(class));
                    !classes.is_empty()
                });
            }
        }
        for (name, _, class) in constructed {
            let classes = all_object_types.entry(name.clone()).or_default();
            classes.insert(class.clone());
        }
        all_object_types
    }

    /// Whether the document's record of `cls` answers `method` itself, by a
    /// member, an `unknown` handler or what its class system supplies.
    ///
    /// The built-in object methods come from the registry — the same query
    /// `validate_method_on_class` uses, so the `$obj m` and `[cmd] m` paths
    /// cannot disagree about what `TclOO` / snit / itcl supplies for free.
    fn class_record_answers(
        &self,
        cd: &super::types::ClassDef,
        cls: &str,
        method: &str,
        site: &crate::analyser::state::VarCommandSite,
        hierarchy: &super::class_hierarchy::ClassHierarchy,
    ) -> bool {
        let unknown = self
            .class_definer_grammar(cls)
            .and_then(|grammar| grammar.unknown_dispatch_method);
        cd.methods.contains_key(method)
            || cd.class_methods.contains_key(method)
            || self.builtin_object_method_reachable(
                cd,
                method,
                site.receiver.method_reach(),
                site.receiver.receiver_kind(),
                Some(hierarchy),
            )
            || unknown.is_some_and(|name| cd.methods.contains_key(name))
    }

    /// W308 method validation for a `$var method` dispatch where `var` is
    /// known to hold an Object of one of `class_names`.
    ///
    /// A method counts as found when the hierarchy resolves it, a local class
    /// declares it (or it's a class-system built-in such as
    /// `new`/`create`/`destroy`, or an `unknown` handler), it is a
    /// property accessor on a configurable class, an inherited `unknown`
    /// handler exists, the class has an external (unindexed) superclass or
    /// mixin, the receiver var was `oo::objdefine`d, or any candidate class is
    /// a snit metaclass (whose delegation the analyser can't model).  W308
    /// fires only when not found and at least one candidate class is locally
    /// known.
    ///
    /// A dispatch with no method word at all (`$obj` alone) is a different,
    /// unconditional failure — see [`Self::e001_for_bare_object_dispatch`] —
    /// so it is routed there before any method-name-shaped logic runs.
    fn w308_for_object_var(
        &self,
        site: &crate::analyser::state::VarCommandSite,
        class_names: &HashSet<String>,
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
        objdefined_vars: &HashSet<String>,
    ) -> Option<super::types::Diagnostic> {
        let Some(method_name) = site.method_name.as_ref() else {
            return self.e001_for_bare_object_dispatch(site, class_names);
        };
        if let Some(diagnostic) =
            self.registry_instance_diagnostic(site, class_names, objdefined_vars)
        {
            return Some(diagnostic);
        }
        let hierarchy = hierarchy?;
        if class_names
            .iter()
            .any(|cls| self.class_record_postdates(cls, site.cmd_span.start()))
            || self.instance_command_rebound_as_class(site, class_names, hierarchy)
        {
            return None;
        }
        let object_answers = objdefined_vars.contains(&site.var_name)
            && self.redefined_object_may_answer(method_name);
        let mut found = false;
        let mut has_local_class = false;
        let mut hidden: Option<visibility::HiddenMethod> = None;
        let (reach, bucket) = (
            site.receiver.method_reach(),
            super::class_hierarchy::MethodBucket::Instance,
        );
        for cls in class_names {
            if let Some(why) = self.hidden_method(cls, method_name, hierarchy, reach, bucket) {
                has_local_class |= self.result.all_classes.contains_key(cls);
                hidden.get_or_insert(why);
                continue;
            }
            if let Some(provider) = hierarchy.method_target(cls, method_name) {
                found = true;
                // Arity-check only when the receiver's class is
                // unambiguous and the call carries no `{*}` expansion —
                // the same any-uncertainty-abstains convention as the
                // same-file proc/alias arity check
                // (`Analyser::resolve_indirect_call_target`). A method
                // resolved through several *disjoint-arity* candidate
                // classes, or through a `{*}`-expanded call whose
                // runtime argument count is unknowable, is left
                // unchecked rather than risk a false positive.
                if class_names.len() == 1
                    && !(site.has_expand || object_answers)
                    && let Some(diag) = self.method_arity_diagnostic(
                        MethodCall::of_site(site),
                        method_name,
                        provider,
                        cls,
                        hierarchy,
                    )
                {
                    return Some(diag);
                }
                break;
            }
            if let Some(method) = self.inherited_registry_method(cls, method_name, Some(hierarchy))
            {
                let checked = class_names.len() == 1
                    && !objdefined_vars.contains(&site.var_name)
                    && !self.method_set_unknowable(cls, Some(hierarchy), reach);
                if checked && let Some(diag) = Self::registry_call_arity(site, method) {
                    return Some(diag);
                }
                found = true;
                break;
            }
            if let Some(cd) = self.result.all_classes.get(cls) {
                has_local_class = true;
                if self.class_record_answers(cd, cls, method_name, site, hierarchy) {
                    found = true;
                    break;
                }
            }
        }
        if !found {
            found = self.method_found_without_a_provider(
                class_names,
                method_name,
                hierarchy,
                reach,
                has_local_class,
            );
        }
        found |= object_answers;
        // Some class systems have open-ended dispatch (for example wildcard
        // delegation).  The registry declares that property, so method
        // validation abstains without recognising the family by name.
        found |= class_names.iter().any(|cls| {
            self.class_definer_grammar(cls)
                .is_some_and(|grammar| grammar.dynamic_method_dispatch)
        });
        if !found
            && has_local_class
            && Self::method_word_is_literal(method_name)
            && !self.disabled_diagnostics.contains("W308")
        {
            if let Some(why) = hidden {
                return Some(Self::w308_hidden(method_name, &why, site.into()));
            }
            let mut classes_sorted: Vec<&str> = class_names.iter().map(String::as_str).collect();
            classes_sorted.sort_unstable();
            let cls_display = classes_sorted.join(", ");
            return Some(self.w308_diagnostic(
                method_name,
                &cls_display,
                &classes_sorted,
                Some(hierarchy),
                W308DiagnosticSite::from(site),
            ));
        }
        None
    }

    /// Build the W308 (unknown method) diagnostic: anchored on the method
    /// *word* when the dispatch site recorded one (falling back to the
    /// command-head span), with a "did you mean…?" suggestion drawn from
    /// every method callable on the candidate classes — their MRO-resolved
    /// methods plus the implicit `TclOO` object builtins — and a replace
    /// fix targeting the same word.
    fn w308_diagnostic(
        &self,
        method: &str,
        cls_display: &str,
        class_names: &[&str],
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
        site: W308DiagnosticSite,
    ) -> super::types::Diagnostic {
        let candidates = self.w308_instance_candidates(class_names, hierarchy, site);
        Self::w308_with_candidates(method, cls_display, &candidates, site)
    }

    /// The methods an instance-side W308 suggests from: MRO methods of every
    /// candidate class, locally-declared methods (for classes the hierarchy
    /// may not index), and the class system's built-ins this site reaches.
    fn w308_instance_candidates(
        &self,
        class_names: &[&str],
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
        site: W308DiagnosticSite,
    ) -> std::collections::BTreeSet<String> {
        let reach = site.reach;
        let mut candidates: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for cls in class_names {
            if let Some(h) = hierarchy {
                candidates.extend(h.known_methods(self.registry.as_deref(), cls));
            }
            let ancestors = hierarchy.and_then(|h| h.mro_map.get(*cls));
            candidates.extend(
                ancestors
                    .into_iter()
                    .flatten()
                    .map(String::as_str)
                    .chain([*cls])
                    .filter(|class| !self.result.all_classes.contains_key(*class))
                    .filter_map(|class| self.registry_class_methods(class))
                    .flatten()
                    .map(|method| method.name.to_owned()),
            );
            if let Some(cd) = self.result.all_classes.get(*cls) {
                candidates.extend(cd.methods.keys().cloned());
                candidates.extend(cd.class_methods.keys().cloned());
                if let Some(grammar) = self.class_definer_grammar(cls) {
                    candidates.extend(
                        grammar
                            .builtin_object_methods
                            .iter()
                            .filter(|builtin| {
                                grammar.builtin_object_method(builtin.name, reach).is_some()
                                    && self.builtin_on_receiver(
                                        builtin,
                                        cls,
                                        site.receiver,
                                        hierarchy,
                                    )
                            })
                            .map(|builtin| builtin.name.to_string()),
                    );
                }
            }
        }
        candidates
    }

    /// Render a W308 for a method that exists but is not callable from the
    /// site (#2604), anchored like every other W308.
    fn w308_hidden(
        method: &str,
        why: &visibility::HiddenMethod,
        site: W308DiagnosticSite,
    ) -> super::types::Diagnostic {
        crate::analyser::types::Diagnostic::new(
            DiagCode::W308,
            site.method_span.unwrap_or(site.cmd_span),
            why.message(method),
            Severity::Warning,
        )
    }

    /// Render a W308 for `method` with a "did you mean…?" drawn from
    /// `candidates`, anchored on the method word (else the command head),
    /// with a replace fix on the same word.
    fn w308_with_candidates(
        method: &str,
        cls_display: &str,
        candidates: &std::collections::BTreeSet<String>,
        site: W308DiagnosticSite,
    ) -> super::types::Diagnostic {
        let suggestions = crate::text::suggest_similar(
            method,
            candidates.iter().map(String::as_str),
            1,
            crate::text::scaled_max_distance(method),
        );
        let receiver = if site.receiver == ReceiverKind::ClassObject {
            "class object"
        } else {
            "class"
        };
        let mut message = format!("Unknown method '{method}' on {receiver} '{cls_display}'");
        let mut fixes: Vec<super::types::CodeFix> = Vec::new();
        let span = site.method_span.unwrap_or(site.cmd_span);
        if let Some(best) = suggestions.first() {
            use std::fmt::Write as _;
            let _ = write!(message, "; did you mean '{best}'?");
            if let Some(fix_span) = site.method_span {
                fixes.push(super::types::CodeFix {
                    span: fix_span,
                    new_text: (*best).to_string(),
                    description: format!("Replace with '{best}'"),
                    // W308: an edit-distance guess at the intended method.
                    safety: crate::irules_checks::FixSafety::RequiresReview,
                });
            }
        }
        crate::analyser::types::Diagnostic::new(DiagCode::W308, span, message, Severity::Warning)
            .with_fixes(fixes)
    }

    /// **E001** (`TclOO` form) — `$obj` invoked with no method word at all.
    ///
    /// `TclOO`'s per-object command dispatcher requires a method name
    /// before it even attempts method resolution: `set o [C new]; $o`
    /// fails at run time with `wrong # args: should be "o method ?arg
    /// ...?"` regardless of whether the class declares an `unknown`
    /// handler, since the argument-count check runs before any method
    /// lookup — `unknown` is itself only reachable as the *result* of a
    /// failed lookup, and there is no name here to look up (confirmed
    /// against tclsh 9.0.4). This is the object-dispatch analogue of the
    /// registry ensemble's "missing subcommand" E001
    /// ([`Analyser::emit_arity_diagnostics`]) — same failure shape (a
    /// dispatcher invoked with no dispatch word), a different mechanism.
    ///
    /// Fires only when every candidate class is both locally known
    /// (`self.result.all_classes` — an external/unindexed class can't be
    /// vouched for) and a genuine `TclOO` metaclass
    /// (`DefinerFamily::TclOo` — `oo::class`, `oo::abstract`,
    /// `oo::configurable`, `oo::singleton`, …, resolved via the class's
    /// recorded `metaclass` and the registry's `definition_body`, never
    /// a hardcoded name). snit's generated dispatcher proc and `[incr
    /// Tcl]` are different mechanisms this analyser does not model
    /// precisely enough to make the same guarantee, so both abstain
    /// here — the same carve-out the with-method path already applies
    /// to snit (FP-OBJ-05).
    fn e001_for_bare_object_dispatch(
        &self,
        site: &crate::analyser::state::VarCommandSite,
        class_names: &HashSet<String>,
    ) -> Option<super::types::Diagnostic> {
        if site.argc != 0
            || class_names.is_empty()
            || self.site_in_child_interp(site.cmd_span.start())
        {
            return None;
        }
        let all_tcloo = class_names.iter().all(|cls| {
            self.result.all_classes.get(cls).is_some_and(|cd| {
                super::validity::is_tcloo_metaclass(self.registry.as_deref(), &cd.metaclass)
            })
        });
        if !all_tcloo {
            return None;
        }
        Some(crate::analyser::types::Diagnostic::new(
            DiagCode::E001,
            site.cmd_span,
            format!("'{}' requires a method", site.var_name),
            Severity::Error,
        ))
    }

    /// **E001** (`TclOO` form) for a command-substitution head: a bare
    /// `[Dog new]` — or `[make]` where the lattice proves `make` an
    /// object-returning factory — invoked with no method word at all.
    ///
    /// Same failure and same gates as
    /// [`Self::e001_for_bare_object_dispatch`]: `TclOO`'s per-object
    /// dispatcher rejects a zero-word invocation before any method lookup
    /// (tclsh 9.0.4: `wrong # args: should be "::oo::Obj… method ?arg
    /// ...?"`, `-errorcode {TCL WRONGARGS}`), so an `unknown` handler
    /// cannot save it.  Fires only when the produced class is locally
    /// known **and** a genuine `TclOO` metaclass — snit / itcl dispatchers
    /// and external classes abstain, exactly as on the `$var` path.  The
    /// class identity comes from the type lattice / object-handle facts,
    /// never from a spelling match on the head.
    fn e001_for_bare_cmd_dispatch(
        &self,
        site: &crate::analyser::state::CmdCommandSite,
        class_name: Option<&str>,
    ) -> Option<super::types::Diagnostic> {
        if self.site_in_child_interp(site.cmd_span.start()) {
            return None;
        }
        let class_qn = self.canonicalise_class_name(class_name?);
        let is_tcloo = self.result.all_classes.get(&class_qn).is_some_and(|cd| {
            super::validity::is_tcloo_metaclass(self.registry.as_deref(), &cd.metaclass)
        });
        if !is_tcloo {
            return None;
        }
        let inner = substitution_inner(&site.cmd_text);
        Some(crate::analyser::types::Diagnostic::new(
            DiagCode::E001,
            site.cmd_span,
            format!("'{inner}' requires a method"),
            Severity::Error,
        ))
    }

    /// Check a resolved `$obj method …` dispatch's argument count
    /// against the providing class's own method definition — same
    /// arity algorithm as a proc
    /// ([`crate::signature_scan::arity::arity_of`]), since `TclOO`
    /// methods obey identical Tcl argument-binding rules (confirmed
    /// against tclsh 9.0.4).
    ///
    /// A `forward` method (`forward NAME TARGET ?ARG…?`) is `TclOO`'s
    /// version of `interp alias` partial application — its arity is the
    /// target's own arity shifted down by the prepended argument count
    /// (see [`super::validity::shift_arity`]). A bare method name is
    /// *not* a valid forward target — `forward fwd base` fails at run
    /// time with `invalid command name "base"`, confirmed against tclsh
    /// 9.0.4, because `TARGET` is resolved as an ordinary command, and a
    /// `method`/`forward` never creates one. The documented, working
    /// idiom for forwarding to a sibling or inherited method is routing
    /// through the object's own dispatcher, `forward NAME my TARGET
    /// ?ARG…?` (confirmed against tclsh 9.0.4: `my`'s target resolves
    /// through the receiver's full MRO, arity-shifted by any args after
    /// it; `self` is not usable here — it errors at run time with `self
    /// may only be called from inside a method`, since forwarding
    /// doesn't run inside a method body). Both forms, and same-file
    /// proc / registry-builtin targets, are chased through the same
    /// hop-limited loop (mirroring
    /// [`Analyser::resolve_indirect_call_target`]'s guard against a
    /// self-referential cycle, never legitimate Tcl), accumulating the
    /// shift transitively across a chain of forwards.
    fn method_arity_diagnostic(
        &self,
        call: MethodCall<'_>,
        method_name: &str,
        providing_class: &str,
        receiver_class: &str,
        hierarchy: &super::class_hierarchy::ClassHierarchy,
    ) -> Option<super::types::Diagnostic> {
        const MAX_HOPS: u8 = 8;
        let class_def = self.result.all_classes.get(providing_class)?;
        // Instance dispatch (`$obj method`) can only ever reach an
        // *instance* method — a class method (`self method` /
        // `classmethod`, stored in `class_methods`) is called on the
        // class object itself, never on an instance (confirmed against
        // tclsh 9.0.4: `set o [C new]; $o make 1` fails "unknown method"
        // even though `C make 1 2` succeeds). Falling back to
        // `class_methods` here would compute arity from a signature the
        // call could never actually reach.
        let mut method_def = class_def.methods.get(method_name)?;
        let mut prepended_total: u16 = 0;
        let mut arity = None;
        let mut runs_a_member = false;
        for _ in 0..MAX_HOPS {
            if method_def.kind != "forward" {
                arity = Some(method_def.arity());
                break;
            }
            let Some((target, prepended)) = method_def.forward_target.as_ref() else {
                break;
            };
            // `forward m my other` re-dispatches on the same instance. The
            // self-dispatch keyword comes from the registry (which resolves
            // the `::`-qualified spelling itself), not a name literal.
            if self.registry.as_deref().is_some_and(|r| {
                r.method_dispatch_keyword(target)
                    == Some(tcl_registry::MethodDispatchKind::SelfDispatch)
            }) {
                let (next_method, rest) = prepended.split_first()?;
                let next_provider = hierarchy.method_target(receiver_class, next_method)?;
                // `my` dispatches on the same instance, so only an
                // instance method is reachable here too.
                let next_def = self
                    .result
                    .all_classes
                    .get(next_provider)
                    .and_then(|cd| cd.methods.get(next_method))?;
                prepended_total =
                    prepended_total.saturating_add(u16::try_from(rest.len()).unwrap_or(u16::MAX));
                method_def = next_def;
                continue;
            }
            prepended_total =
                prepended_total.saturating_add(u16::try_from(prepended.len()).unwrap_or(u16::MAX));
            let bare = target.strip_prefix("::").unwrap_or(target);
            if let Some(def) = self
                .result
                .all_procs
                .get(target)
                .or_else(|| self.result.all_procs.get(&format!("::{target}")))
            {
                arity = Some(def.arity());
                break;
            }
            if !bare.contains("::")
                && let Some(sig) = self.registry.as_deref().and_then(|r| r.get(bare))
            {
                if !sig.options.is_empty() && prepended.iter().any(|word| word.starts_with('-')) {
                    return None;
                }
                let Some(word) = prepended.first().filter(|_| !sig.subcommands.is_empty()) else {
                    arity = Some(sig.arity);
                    break;
                };
                // `forward m string length` runs one member of an ensemble,
                // whose arity counts the words after its name.
                let member = sig.resolve_subcommand(word).filter(|member| {
                    member.options.is_empty()
                        && member.sub_subcommands.is_empty()
                        && member.arity_windows.is_empty()
                })?;
                prepended_total = prepended_total.saturating_sub(1);
                arity = Some(member.arity);
                runs_a_member = true;
                break;
            }
            return None;
        }
        let arity = super::validity::shift_arity(arity?, prepended_total);
        // `call.argc` counts the method-name word too; the method's own
        // argument count is one fewer.
        let nargs = call.argc.saturating_sub(1);
        let display_name = format!("{} {method_name}", call.receiver);
        super::validity::arity_verdict(
            &display_name,
            arity,
            nargs,
            false,
            call.cmd_span,
            None,
            None,
        )
        .filter(|_| !runs_a_member || self.methods_are_settled(receiver_class, hierarchy))
        .filter(|_| {
            !self.unread_definition_may_add([receiver_class], method_name, hierarchy)
                && !self.unseen_definition_may_add(
                    Receivers::ObjectsOf(&[receiver_class]),
                    method_name,
                    hierarchy,
                )
        })
    }

    /// Build the [`W307KnownNames`] universe: registry command names, user proc
    /// qualified names + their simple-name tails, and class simple-name tails.
    fn build_w307_known_names(&self, registry: &tcl_registry::CommandRegistry) -> W307KnownNames {
        let cmds: HashSet<String> = registry.command_names().map(str::to_string).collect();
        let procs: HashMap<String, u32> = self
            .result
            .all_procs
            .iter()
            .map(|(qn, def)| (qn.clone(), def.name_span.start()))
            .collect();
        let proc_by_tail = super::unresolved::group_defs_by_tail(
            self.result
                .all_procs
                .iter()
                .map(|(qn, def)| (qn, def.name_span.start())),
        );
        let class_by_tail = super::unresolved::group_defs_by_tail(
            self.result
                .all_classes
                .iter()
                .map(|(qn, def)| (qn, def.name_span.start())),
        );
        W307KnownNames {
            cmds,
            procs,
            proc_by_tail,
            class_by_tail,
        }
    }

    /// The canonical class a *written* command name reaches at `call_off`
    /// after following `rename` and `interp alias` indirection, or `None`
    /// when it reaches no live class.
    ///
    /// `rename Dog Cat` makes `Cat` the class command: tclsh8.6.14 and
    /// tclsh9.0.4 both accept `set d [Cat new]; $d bark` and both reject
    /// `$d fly` with `unknown method "fly": must be bark or destroy`. The
    /// class's own identity is unchanged by the rename — its `ClassDef` and
    /// method table are still keyed by `::Dog` — so this resolves *forward*
    /// through `renamed_commands` (which maps `new → old`) and returns the
    /// canonical name, which is what the method lookup needs.
    ///
    /// The hop walk itself — order gating, the eight-hop cap, and the
    /// argument-prepending decline — lives in
    /// [`crate::analyser::indirection::walk`], which the LSP's navigation
    /// providers consume through the same entry point: a class
    /// that go-to-definition follows a rename to and a class this pass types a
    /// constructor through can never be resolved by two different rules.
    /// What stays here is the part that is genuinely class-specific — class
    /// -name canonicalisation and the liveness question at the terminal name.
    ///
    /// The two hop kinds are not symmetric in that liveness question, and the
    /// asymmetry is deliberate:
    ///
    /// - A `rename` moves the command once and for all, so the old name being
    ///   gone afterwards is exactly what freed it up — chasing back through it
    ///   is always valid. [`Self::class_live_by_name_for_call`] already
    ///   encodes this by treating a rename *source* class as unconditionally
    ///   live.
    /// - An `interp alias` is re-resolved by name on every invocation, so its
    ///   target must resolve to a live command at the call site — but "live"
    ///   is judged where the chain *terminates*, not at the alias hop itself:
    ///   the target may be another alias or a rename destination (`rename Dog
    ///   Cat; interp alias {} Pup {} Cat` — `Pup new` builds a Dog,
    ///   tclsh8.6.14/9.0.4-confirmed), and demanding a directly-live class at
    ///   the hop breaks exactly those chains. A chain that ends *on* an alias
    ///   target requires the strict direct-class check there — a rename
    ///   *source* name is vacated, so an alias pointing at it fails `invalid
    ///   command name` at run time (tclsh8.6.14/9.0.4-confirmed) and the
    ///   lenient rename-source rule below must not resurrect it.
    fn class_reachable_by_indirection(&self, written: &str, call_off: u32) -> Option<String> {
        let hop = crate::analyser::indirection::walk(&self.result, written, call_off, &|name| {
            self.canonicalise_class_name(name)
        })?;
        let live = match hop.last_hop {
            crate::analyser::indirection::LastHop::Alias => {
                self.class_live_for_call(&hop.target, call_off)
            }
            crate::analyser::indirection::LastHop::Rename => {
                self.class_live_by_name_for_call(&hop.target, call_off)
            }
        };
        live.then_some(hop.target)
    }

    /// Whether the dispatch site at `off` runs inside a **child
    /// interpreter's** evaluation body (the analyser's synthetic `@interp@…`
    /// scope domain).  The object classes the E001
    /// gates vouch for live in the *main* interpreter's command table; a
    /// child interpreter has its own, in which the class command does not
    /// exist at all (`interp create sub; interp eval sub {[Dog new]}` fails
    /// `invalid command name "Dog"` in the child — a different error the
    /// unresolved-command machinery owns), so the `TclOO` zero-word E001
    /// abstains there rather than assert main-interp object semantics.
    fn site_in_child_interp(&self, off: u32) -> bool {
        crate::analyser::scope::command_resolution_namespace_at(&self.result.global_scope, off)
            .contains("@interp@")
    }

    /// The W308 abstentions that hold without a method provider: an
    /// inherited `unknown`-style handler, a method set that cannot be
    /// enumerated, or a property accessor the class system generates.
    fn method_found_without_a_provider(
        &self,
        class_names: &HashSet<String>,
        method_name: &str,
        hierarchy: &super::class_hierarchy::ClassHierarchy,
        reach: tcl_registry::definer::MethodReach,
        has_local_class: bool,
    ) -> bool {
        // Inherited fallback handler via MRO.  Its name belongs to the
        // class-system grammar, not this consumer.
        let inherited_fallback = has_local_class
            && class_names.iter().any(|cls| {
                self.class_definer_grammar(cls)
                    .and_then(|grammar| grammar.unknown_dispatch_method)
                    .is_some_and(|name| hierarchy.method_target(cls, name).is_some())
            });
        // The class's method set cannot be enumerated — an external
        // superclass or mixin, opaque metaclass-spliced inheritance, or
        // members installed reflectively — so a method might exist that this
        // index cannot see.
        let unknowable = has_local_class
            && class_names.iter().any(|cls| {
                self.result.all_classes.contains_key(cls)
                    && self.method_set_unknowable(cls, Some(hierarchy), reach)
            });
        // A method the class system generates from the class's declared
        // properties (`oo::configurable`'s `configure`); no member table or
        // MRO provider entry carries one.
        inherited_fallback
            || unknowable
            || self.unread_definition_may_add(class_names, method_name, hierarchy)
            || self.unseen_definition_may_add(
                Receivers::ObjectsOf(&class_names.iter().map(String::as_str).collect::<Vec<_>>()),
                method_name,
                hierarchy,
            )
            || class_names.iter().any(|cls| {
                hierarchy.is_property_accessor(self.registry.as_deref(), cls, method_name)
                    || self.exports_unlisted_method(cls, method_name, Some(hierarchy))
                    || self.registry_class_supplies_method(cls, method_name, hierarchy)
            })
    }

    /// Whether `class_q`, or a class it inherits from, is a registry class
    /// that declares `method`. A document that extends such a class with
    /// `oo::define` records only the members it adds.
    fn registry_class_supplies_method(
        &self,
        class_q: &str,
        method: &str,
        hierarchy: &super::class_hierarchy::ClassHierarchy,
    ) -> bool {
        let Some(registry) = self.registry.as_deref() else {
            return false;
        };
        hierarchy.mro_map.get(class_q).is_some_and(|mro| {
            mro.iter().any(|ancestor| {
                let name = ancestor.trim_start_matches("::");
                self.result
                    .all_classes
                    .get(ancestor)
                    .is_some_and(|record| record.via_define)
                    && registry.instance_method(name, method).is_some()
            })
        })
    }

    /// Whether a bareword instance command (`Cc create E`) also names a class
    /// that none of its classes could have made: the command was rebound
    /// (`E destroy; oo::class create E`), so the instance's class says
    /// nothing about the call. An instance of a metaclass *is* that class.
    fn instance_command_rebound_as_class(
        &self,
        site: &crate::analyser::state::VarCommandSite,
        class_names: &HashSet<String>,
        hierarchy: &super::class_hierarchy::ClassHierarchy,
    ) -> bool {
        if site.receiver != crate::analyser::state::DispatchReceiver::InstanceCommand {
            return false;
        }
        let bare = site.var_name.trim_start_matches("::");
        let is_class = self.result.all_classes.contains_key(site.var_name.as_str())
            || self.result.all_classes.contains_key(&format!("::{bare}"));
        is_class
            && !class_names
                .iter()
                .any(|cls| self.instances_are_classes(cls, Some(hierarchy)))
    }

    /// Whether `class_q`'s recorded definition was created *after* a
    /// load-time call at `call_off`.  A document that creates a class twice
    /// under one name (a test suite re-creating `C` per case) keeps only the
    /// last definition, whose method tables say nothing about a call that ran
    /// against an earlier one, so W308 abstains there.  A call inside a proc
    /// or method body runs later and is not affected.
    fn class_record_postdates(&self, class_q: &str, call_off: u32) -> bool {
        !self.result.offset_is_inside_any_definition_body(call_off)
            && self
                .result
                .all_classes
                .get(class_q)
                .is_some_and(|cd| cd.name_span.start() > call_off)
    }

    /// Whether `qualified` names a class that is still live at `call_off`
    /// — shared by the constructor-recognition sites (`[Cls new]` direct
    /// calls and `set x [Cls new]` variable assignments alike), which
    /// otherwise duplicate the identical `all_classes.get(...).is_some_and(...)`
    /// call three times over.
    fn class_live_for_call(&self, qualified: &str, call_off: u32) -> bool {
        self.result
            .all_classes
            .get(qualified)
            .is_some_and(|c| self.fact_live_for_call(qualified, c.name_span.start(), call_off))
    }

    /// The object classes `site`'s receiver may hold that are still live
    /// *at this dispatch*: everything [`Self::aggregate_object_types`]
    /// recorded for the variable, unioned with the object-type lattice's
    /// scope-keyed binding for the same name at the same offset
    /// ([`crate::object_types::ObjectHandleFacts::classes_in_scope`]).
    ///
    /// The lattice read is what keeps this diagnostic and the LSP's
    /// navigation from disagreeing on one document: a handle the lattice can
    /// type — e.g. `set b [$a make]`, the method-return edge — must never
    /// draw the W307 "cannot statically analyse" warning that hover and
    /// go-to-definition contradict.  Only the
    /// *scoped* map is read (never the scope-blind union), so a same-named
    /// variable in an unrelated proc cannot enable a false W308/E001 here.
    ///
    /// A class deleted before the dispatch cannot answer it, so its method
    /// table says nothing about the call; a class deleted only afterwards is
    /// fully live here and must still be checked. An empty result means the
    /// site has no usable
    /// object type left, and the caller falls through to the W307 path
    /// exactly as it did when the type was dropped wholesale.
    fn live_classes_at_dispatch(
        &self,
        all_object_types: &std::collections::HashMap<String, HashSet<String>>,
        site: &crate::analyser::state::VarCommandSite,
    ) -> HashSet<String> {
        let call_off = site.cmd_span.start();
        if site.receiver == crate::analyser::state::DispatchReceiver::InstanceCommand {
            return match indirection::instance_command_at(&self.result, &site.var_name, call_off) {
                indirection::InstanceCommandLookup::Instance(class)
                    if self.class_live_by_name_for_call(class, call_off) =>
                {
                    HashSet::from([class.clone()])
                }
                _ => HashSet::new(),
            };
        }
        let lattice = self
            .result
            .object_handle_facts
            .classes_in_scope(call_off, &site.var_name);
        all_object_types
            .get(&site.var_name)
            .into_iter()
            .chain(lattice)
            .flatten()
            .filter(|cls| self.class_live_by_name_for_call(cls, call_off))
            .map(|cls| self.recorded_class_name(cls))
            .collect()
    }

    /// Whether an object of `class` can be the result of a procedure that a
    /// file which the document runs defines again.
    fn is_unsure_result(&self, class: &str) -> bool {
        let facts = &self.result.object_handle_facts;
        facts.runs_files && facts.implicit_results(class).next().is_some()
    }

    /// `diag`, about an object of one of `classes` that a command returned.
    fn with_result_subject<'a>(
        &self,
        diag: super::types::Diagnostic,
        classes: impl IntoIterator<Item = &'a String>,
    ) -> super::types::Diagnostic {
        let facts = &self.result.object_handle_facts;
        let mut procedures: Vec<Box<str>> = classes
            .into_iter()
            .flat_map(|class| facts.implicit_results(class))
            .map(Box::from)
            .collect();
        procedures.sort_unstable();
        if procedures.is_empty() {
            return diag;
        }
        diag.with_subject(super::types::DiagnosticSubject::ProcedureResult(
            procedures.into(),
        ))
    }

    /// An object can have been destroyed and another one made under its name
    /// (`$o destroy; B create $o`).
    fn add_classes_made_again(&self, classes: &mut HashSet<String>) {
        let facts = &self.result.object_handle_facts;
        for (offset, variable, class) in &facts.made_again {
            let known = facts.classes_in_scope(*offset, variable).into_iter();
            if known
                .flatten()
                .any(|class| classes.contains(&self.recorded_class_name(class)))
            {
                classes.insert(self.recorded_class_name(class));
            }
        }
    }

    /// Whether a call can run something else when the word in front of `method`
    /// is empty: the handler for unknown commands, a command with an empty
    /// name, or after `{*}` the command that `method` names.
    fn empty_head_runs(&self, is_expanded: bool, method: Option<&str>) -> bool {
        let Some(registry) = self.registry.as_deref() else {
            return false;
        };
        let is_command = |name: &str| {
            let mut procedures = self.result.all_procs.keys();
            registry.get(name).is_some()
                || self.extra_commands.contains(name)
                || procedures.any(|known| tcl_syntax::naming::key_tail(known) == name)
        };
        self.result.object_handle_facts.runs_unresolved
            || self
                .extra_commands
                .iter()
                .any(|name| crate::alias::is_unresolved_handler(registry, name))
            || is_expanded && method.is_some_and(is_command)
    }

    /// The `all_classes` key for a lattice class name. The registry spells
    /// its classes without the leading `::` that an `oo::define` record has.
    fn recorded_class_name(&self, class: &str) -> String {
        let qualified = crate::naming::normalise_qualified_name(class);
        if !self.result.all_classes.contains_key(class)
            && self.result.all_classes.contains_key(&qualified)
        {
            return qualified;
        }
        class.to_owned()
    }

    /// Whether the class `name` is still live at `call_off` — the
    /// by-written-name wrapper around [`Self::class_live_for_call`], for the
    /// type-lattice class names [`Self::aggregate_object_types`] collects.
    ///
    /// Gating at the dispatch offset rather than at file end is what keeps
    /// a class *used before a later deletion* diagnosable: the dispatch runs
    /// while the class is alive, so its methods are exactly as checkable as
    /// if the deletion were not there. `fu.types` is flow-insensitive and
    /// carries no offset of its own, but the *dispatch site* does
    /// (`VarCommandSite::cmd_span`), and that is the offset that decides
    /// whether the call succeeds — the same granularity the constructor sites
    /// use.
    ///
    /// A name this file declares no class for (a cross-file or
    /// registry-provided class) has no deletion fact to check and stays
    /// live.
    ///
    /// # A rename to a name is re-establishment, not deletion
    ///
    /// `rename Dog Cat` records a deletion of `::Dog`, which is right for
    /// the *command name* — `Dog new` genuinely fails afterwards. It is
    /// wrong for the *class*, which is alive and well under its new name,
    /// along with every object already constructed from it.
    ///
    /// Oracle (tclsh8.6 and tclsh9.0): after `set d [Dog new]` and `rename
    /// Dog Cat`, `$d bark` returns `woof` and `$d fly` fails with `unknown
    /// method "fly"`. Treating the class as dead dropped that W308.
    ///
    /// So a class named as some rename's *source* stays live here. The
    /// command-name question is a different one and keeps using
    /// [`Self::fact_live_for_call`] directly, which is what still lets
    /// `Dog new` draw its W123.
    fn class_live_by_name_for_call(&self, name: &str, call_off: u32) -> bool {
        let qualified = self.canonicalise_class_name(name);
        if self
            .result
            .renamed_commands
            .values()
            .any(|old| *old == qualified)
        {
            return true;
        }
        self.result
            .all_classes
            .get(&qualified)
            .is_none_or(|c| self.fact_live_for_call(&qualified, c.name_span.start(), call_off))
    }

    /// True when `v` resolves to a known, *live* command at `call_off`: a
    /// registry name, a user proc (bare / `::`-qualified / tail), or a
    /// class command. A proc/class renamed or deleted away with no later
    /// re-establishment does not count: suppressing W307 on a dead
    /// dynamic-dispatch value would be wrong — confirmed against tclsh 8.6.14
    /// that calling it still fails "invalid command name".  Reuses
    /// `fact_live_for_call` rather than re-deriving the same question.
    fn is_known_command(&self, known: &W307KnownNames, v: &str, call_off: u32) -> bool {
        let live_at =
            |qualified: &str, off: u32| self.fact_may_be_live_for_call(qualified, off, call_off);
        let by_tail_live = |defs_by_tail: &HashMap<String, Vec<(String, u32)>>| {
            defs_by_tail
                .get(v)
                .is_some_and(|defs| defs.iter().any(|(qn, off)| live_at(qn, *off)))
        };
        // A class created again after a `destroy` is live from its own latest
        // creation, not from the one its merged record names.
        let class_live = |qualified: &str, latest: u32| {
            live_at(
                qualified,
                self.establishment_in_effect_at(qualified, call_off, latest),
            )
        };
        let global = format!("::{v}");
        known.cmds.contains(v)
            || known.procs.get(v).is_some_and(|&off| live_at(v, off))
            || by_tail_live(&known.proc_by_tail)
            || known.procs.get(&global).is_some_and(|&off| live_at(&global, off))
            || known
                .class_by_tail
                .get(v)
                .is_some_and(|defs| defs.iter().any(|(qn, off)| class_live(qn, *off)))
            || self
                .result
                .all_classes
                .get(&global)
                .is_some_and(|c| class_live(&global, c.name_span.start()))
            // A command bound by `CLASS create NAME`.
            || self.result.created_instance_commands.contains(v)
    }

    /// Decide whether a `$var <method>` dispatch site is suppressed (no W307).
    ///
    /// Suppressed when SCCP proves the value is a known command; when an
    /// `in_method` dispatch lacks a proven non-command value; when the var is a
    /// proc parameter or is dispatched ≥2 times in scope (and not tainted /
    /// SCCP-non-command); when a namespaced-ensemble composition resolves; when
    /// the var is an object-factory local or a class instance member; or when
    /// it's a callback-array slot without SCCP non-command evidence.
    fn w307_site_suppressed(
        &self,
        site: &crate::analyser::state::VarCommandSite,
        ctx: &W307Ctx<'_>,
    ) -> bool {
        // Resolve the dispatch's value first: prefer the exact SSA use-version,
        // falling back to the merged constset.  This drops the merged-set false
        // positive on a variable reassigned from a non-command to a known
        // command before the dispatch (`set c x; set c puts; $c ...`).
        let precise = w307_precise_cmd_values(
            ctx.func_ranges,
            ctx.fu_by_qname,
            site.cmd_span.start(),
            &site.var_name,
        );
        let effective = precise
            .as_ref()
            .or_else(|| ctx.all_constsets.get(&site.var_name));
        let call_off = site.cmd_span.start();
        // SCCP concrete evidence the value IS a known command — suppress.
        if effective.is_some_and(|v| {
            !v.is_empty()
                && v.iter()
                    .all(|x| self.is_known_command(ctx.known, x, call_off))
        }) {
            return true;
        }
        // SCCP concrete evidence the value is NOT a command: every feasible
        // value is a literal and none is a known command.  When SCCP proves
        // this, the heuristic object-dispatch suppressions below (in-method,
        // proc-param / multi-dispatch) must not silence the real "invalid
        // command name" hazard (FP-OBJ-09).
        let sccp_not_command = effective.is_some_and(|v| {
            !v.is_empty()
                && v.iter()
                    .all(|x| !self.is_known_command(ctx.known, x, call_off))
        });
        // ``in_method`` short-circuits W307 because OO methods routinely use
        // ``$obj method`` patterns — unless SCCP proves a non-command value.
        if site.in_method && !sccp_not_command {
            return true;
        }
        // Proc-parameter / multi-dispatch object-dispatch suppression: a
        // dispatch on a parameter of the enclosing proc (any count), or on a
        // non-parameter local dispatched ≥2 times in the same scope, is
        // evidenced object usage — suppress unless the var is tainted.
        let idx = w307_enclosing_idx(ctx.proc_body_ranges, site.cmd_span.start());
        let encl_qname = idx.map_or(W307_TOP_SCOPE, |i| ctx.proc_body_ranges[i].2.as_str());
        let is_param = idx.is_some_and(|i| ctx.proc_body_ranges[i].3.contains(&site.var_name));
        let dispatch_count = ctx
            .dispatch_counts
            .get(&(encl_qname.to_owned(), site.var_name.clone()))
            .copied()
            .unwrap_or(0);
        let dispatcher_suppressed = is_param || dispatch_count >= 2;
        let tainted = ctx
            .tainted_by_scope
            .get(encl_qname)
            .is_some_and(|s| s.contains(&site.var_name));
        if dispatcher_suppressed && !tainted && !sccp_not_command {
            return true;
        }
        // Namespaced-ensemble dispatch: `${ns}::tail` / `$ns::tail` where `ns`
        // holds a namespace prefix and `::tail` composes a qualified command
        // path (tcllib's logger / dns / irc modules use this).  When the prefix
        // is an SCCP const and *every* composed name `<value>::tail` resolves to
        // a known command/proc/class, the dispatch is statically resolvable —
        // suppress.  A composition that resolves to nothing still fires.
        if let Some((prefix, tail)) =
            parse_namespaced_ensemble(&self.source, site.cmd_span, self.lexer_config())
            && let Some(values) = ctx.all_constsets.get(&prefix)
            && !values.is_empty()
            && values
                .iter()
                .all(|v| self.is_known_command(ctx.known, &format!("{v}::{tail}"), call_off))
        {
            return true;
        }
        // Object-factory provenance: `$var` holds a factory result in this scope
        // — a designed object handle, so the dispatch is not a static error.
        if ctx
            .factory_object_ranges
            .iter()
            .any(|(s, e, names)| *s <= call_off && call_off <= *e && names.contains(&site.var_name))
        {
            return true;
        }
        // Class instance-variable dispatch inside the class body (component /
        // sub-object) — W307 exemption.
        if ctx
            .snit_var_ranges
            .iter()
            .any(|(s, e, vars)| *s <= call_off && call_off <= *e && vars.contains(&site.var_name))
        {
            return true;
        }
        // Callback-registration array slot: `$state(-command)` /
        // `$state(doneCallback)` dispatches a command the user registered into a
        // switch-style option / callback slot. Unless SCCP has concrete evidence
        // the slot holds a non-command (handled above via `sccp_not_command`,
        // e.g. `array set state {-command notACommand}` or
        // `set state(-command) notACommand`), treat it as a designed callback
        // dispatch (FP-OBJ-10).
        if !sccp_not_command && is_callback_array_slot(&site.var_name) {
            return true;
        }
        false
    }

    fn compute_factory_object_ranges(
        &self,
        cu: &crate::compilation_unit::CompilationUnit,
        registry: &tcl_registry::CommandRegistry,
    ) -> Vec<(u32, u32, HashSet<String>)> {
        // Grouped by tail (unfiltered by deletion — `is_object_returning_head`
        // below does that, file-end granularity: this predicate classifies
        // a bare head with no specific call site in hand, unlike
        // `w307_site_suppressed`'s per-site checks). A class renamed or
        // deleted away with no later re-establishment can't actually
        // produce an object, so a `set x [ClassName new]` where
        // `ClassName` is dead must not mark `x` a factory local (on tclsh
        // 8.6.14 the constructor call itself fails "invalid command name"
        // first).
        let class_by_tail = super::unresolved::group_defs_by_tail(
            self.result
                .all_classes
                .iter()
                .map(|(qn, def)| (qn, def.name_span.start())),
        );
        let is_user_proc = |head: &str| {
            self.result.all_procs.contains_key(head)
                || self.result.all_procs.contains_key(&format!("::{head}"))
        };
        // A command head whose value-returning invocation yields an object
        // handle (excluding user procs, which the fixpoint classifies).
        let is_object_returning_head = |head: &str| -> bool {
            if class_by_tail.get(head).is_some_and(|defs| {
                defs.iter()
                    .any(|(qn, off)| self.fact_live_at_file_end(qn, *off))
            }) {
                return true;
            }
            let global = format!("::{head}");
            if self
                .result
                .all_classes
                .get(&global)
                .is_some_and(|c| self.fact_live_at_file_end(&global, c.name_span.start()))
            {
                return true;
            }
            if head.contains("::") {
                let qualified = if head.starts_with("::") {
                    head.to_string()
                } else {
                    format!("::{head}")
                };
                // A known user proc defers to the fixpoint (returns false here).
                if self.result.all_procs.contains_key(&qualified) {
                    return false;
                }
                // A registered command with an explicit non-OBJECT return type
                // (http::*, clock::*, …) is not a factory.
                if let Some(spec) = registry.get(head).or_else(|| registry.get(&qualified))
                    && let Some(rt) = spec.return_type
                    && rt != tcl_registry::TclType::Object
                {
                    return false;
                }
                // Unregistered `::pkg::cmd` — treat as a factory (the tcllib
                // convention; documented heuristic).
                return true;
            }
            false
        };

        // All analysable units: top level + procedures (not methods, which are
        // `in_method`-suppressed for W307 anyway).
        let units: Vec<(&str, &crate::compilation_unit::FunctionUnit)> =
            std::iter::once((W307_TOP_SCOPE, &cu.top_level))
                .chain(cu.procedures.iter().map(|(q, fu)| (q.as_str(), fu)))
                .collect();

        // Per-proc: factory-local vars (non-user-proc factory heads), the last
        // returned var, and the `{var -> rhs command head}` assignment map.
        let mut maps = FactoryMaps::default();
        for (qname, fu) in &units {
            seed_factory_maps(
                qname,
                fu,
                &is_object_returning_head,
                &is_user_proc,
                &mut maps,
                self.lexer_config(),
            );
        }
        let FactoryMaps {
            mut factory_locals,
            assigns,
            return_var,
            mut object_returning,
        } = maps;
        // A proc returning one of its own factory locals is object-returning.
        for (qname, rv) in &return_var {
            if let Some(rv) = rv
                && factory_locals.get(qname).is_some_and(|s| s.contains(rv))
            {
                object_returning.insert(qname.clone());
            }
        }

        // Bare-name → qualified-name index for resolving relative call heads.
        let mut bare_to_qnames: FxHashMap<&str, Vec<&str>> = FxHashMap::default();
        for qname in cu.ir_module.procedures.keys() {
            let bare = qname.rsplit_once("::").map_or(qname.as_str(), |(_, t)| t);
            bare_to_qnames.entry(bare).or_default().push(qname.as_str());
        }

        propagate_object_returning(
            &return_var,
            &assigns,
            &bare_to_qnames,
            &mut object_returning,
            &mut factory_locals,
        );

        // Materialise ranges (top level spans the whole source).
        let mut ranges = Vec::new();
        for (qname, names) in factory_locals {
            if names.is_empty() {
                continue;
            }
            if qname == W307_TOP_SCOPE {
                ranges.push((0, u32::MAX, names));
            } else if let Some(p) = cu.ir_module.procedures.get(&qname) {
                ranges.push((p.span.start(), p.span.end(), names));
            }
        }
        ranges
    }

    /// [`Self::objdefined_vars`] plus every variable assigned a copy of one
    /// (`set b [oo::copy $a]`), to a fixpoint. A copy keeps the source's
    /// per-object methods and mixins (tclsh 8.6.18 / 9.0.4), so a copied
    /// receiver is typed by its class (#2609) but its method set is as open
    /// as its source's.
    fn objdefined_vars_through_copies(
        &self,
        cu: &crate::compilation_unit::CompilationUnit,
        registry: &tcl_registry::CommandRegistry,
    ) -> HashSet<String> {
        let mut out = self.objdefined_vars.clone();
        if out.is_empty() {
            return out;
        }
        let context = self
            .context
            .as_deref()
            .map(tcl_registry::model::ContextRegistry::context);
        let mut copies: Vec<(String, String)> = Vec::new();
        let units = std::iter::once(&cu.top_level)
            .chain(cu.procedures.values())
            .chain(cu.methods.values());
        for fu in units {
            for stmt in fu.cfg.blocks.values().flat_map(|b| &b.statements) {
                let crate::ir::Statement::AssignValue { name, value, .. } = stmt else {
                    continue;
                };
                let Some((head, words)) =
                    crate::value_shapes::parse_command_substitution_with_config(
                        value.trim(),
                        self.lexer_config(),
                    )
                else {
                    continue;
                };
                let args: Vec<&str> = words.iter().map(String::as_str).collect();
                if let Some(index) =
                    crate::type_infer::copy_source_index(registry, context, &head, &args)
                {
                    let source = crate::naming::normalise_var_name(args[index]);
                    copies.push((name.clone(), source.to_string()));
                }
            }
        }
        let mut changed = true;
        while changed {
            changed = false;
            for (dst, src) in &copies {
                if out.contains(src) && out.insert(dst.clone()) {
                    changed = true;
                }
            }
        }
        out
    }

    /// W307 — non-literal command name (variable / command-sub
    /// used as command head) and W308 (unknown method on object).
    ///
    /// Walks every recorded
    /// site in [`Self::var_command_sites`] / [`Self::cmd_command_sites`] and
    /// emits W307 unless the command head is statically resolvable to a finite
    /// set of known command names, an OBJECT of a known class (→ W308 method
    /// check), or a positive OO-dispatch signal (`$self`, `my`/`self`
    /// self-dispatch, namespaced ensemble, callback-array, dict-with unpack).
    pub(super) fn emit_var_command_diagnostics(
        &mut self,
        cu: &crate::compilation_unit::CompilationUnit,
        registry: &tcl_registry::CommandRegistry,
    ) {
        use std::collections::HashMap;

        if self.var_command_sites.is_empty()
            && self.cmd_command_sites.is_empty()
            && self.class_command_sites.is_empty()
        {
            return;
        }
        // Proc-name literals held as dispatch-table values
        // (`array set` pairs, `dict create`/`dict set` values, `set arr(k) v`)
        // become command references when the table is consumed by one of the
        // dispatch sites this pass walks — so find-references reaches the
        // table entry, and a rename rewrites it alongside the proc (keeping
        // the dispatch working).
        self.emit_dispatch_table_command_references(cu);
        // Classes other documents write join the view for the checks below
        // and leave it again at the end (#2613).
        let displaced = self.admit_foreign_classes();
        self.computed_definitions.take();
        // Aggregate type-lattice knowledge (var name → class qualified names)
        // so W308 can validate methods against the class hierarchy.
        let constructed = self.harvest_constructor_object_types(cu);
        let all_object_types = self.aggregate_object_types(cu, &constructed);
        let sets = self.result.object_handle_facts.sets.values_mut();
        for set in sets.flatten().filter(|set| set.classes.is_empty()) {
            let mut same = constructed.iter().filter(|(_, span, _)| *span == set.span);
            set.classes
                .extend(same.next().map(|(.., class)| class.clone()));
        }

        // Build the class hierarchy once for W308 method
        // resolution (uses the ``ClassHierarchy``).
        let hierarchy = if self.result.all_classes.is_empty() {
            None
        } else {
            Some(super::class_hierarchy::build_class_hierarchy(
                self.result.all_classes.clone(),
            ))
        };

        // Aggregate constant-string knowledge (var name → flat CONST/CONSTSET
        // value set) across every function in the CompilationUnit.
        let all_constsets = aggregate_constsets(cu, self.registry.as_deref());

        // Build the "known commands" universe — registry + user procs + class
        // tail names.
        let known = self.build_w307_known_names(registry);

        // Per-SSA-version refinement: map each
        // function to its source range + FunctionUnit so the W307
        // suppression can read the value at the dispatch's *exact* SSA
        // use-version instead of the merged set.  The top-level scope covers the
        // whole source; a proc's narrower range wins where it contains
        // the offset.  Methods are ``in_method``-suppressed, so
        // they are left out.
        let mut func_ranges: Vec<(String, u32, u32)> =
            vec![(W307_TOP_SCOPE.to_owned(), 0, u32::MAX)];
        let mut fu_by_qname: HashMap<String, &crate::compilation_unit::FunctionUnit> =
            HashMap::new();
        fu_by_qname.insert(W307_TOP_SCOPE.to_owned(), &cu.top_level);
        for (qname, fu) in &cu.procedures {
            fu_by_qname.insert(qname.clone(), fu);
            if let Some(ir_proc) = cu.ir_module.procedures.get(qname) {
                func_ranges.push((qname.clone(), ir_proc.span.start(), ir_proc.span.end()));
            }
        }

        // Drain sites so we can borrow self.result mutably below.
        let sites = std::mem::take(&mut self.var_command_sites);
        let objdefined_vars = self.objdefined_vars_through_copies(cu, registry);
        // Object-factory locals: vars holding a factory result (`set x [Class
        // new]` / `set x [::ns::factory]` / `set x [object_returning_proc]`).
        // A `$x method` dispatch on one suppresses W307 (designed object usage).
        let factory_object_ranges = self.compute_factory_object_ranges(cu, registry);
        // Snit / OO instance-variable dispatch: `$mytree get` where `mytree` is
        // a class instance variable and the dispatch sits inside the class body
        // (including non-method helper `proc`s that `upvar` it). An instance var
        // holds a component / sub-object, so dispatching on it is designed usage
        // — suppress W307.  `snit_var_ranges` is built from every
        // `ClassDef`'s body span + declared `variables`.
        let snit_var_ranges: Vec<(u32, u32, &Vec<String>)> = self
            .result
            .all_classes
            .values()
            .filter(|cd| !cd.variables.is_empty())
            .map(|cd| (cd.body_span.start(), cd.body_span.end(), &cd.variables))
            .collect();

        // **Proc-parameter / multi-dispatch object-dispatch suppression.**
        // A dispatch on a proc
        // *parameter* — `proc walk {tree} { $tree visit }` — is object
        // dispatch the user has documented as the proc's API contract, not a
        // static error.  A non-parameter local dispatched ≥2 times in the same
        // scope is likewise evidenced object usage (a single dispatch could be
        // a typo; repeated use is clearly designed).  Build, per enclosing
        // proc body, its parameter set and the per-var dispatch count, plus a
        // taint carve-out: a *tainted* var is never suppressed (dispatching a
        // user-controlled command name is an injection risk regardless of how
        // many times it appears).  [`W307_TOP_SCOPE`] is the sentinel for statements
        // outside any proc body.
        let mut proc_body_ranges: Vec<(u32, u32, String, HashSet<String>)> = self
            .result
            .all_procs
            .iter()
            .map(|(qname, pdef)| {
                let params: HashSet<String> = pdef.params.iter().map(|p| p.name.clone()).collect();
                (
                    pdef.body_span.start(),
                    pdef.body_span.end(),
                    qname.clone(),
                    params,
                )
            })
            .collect();
        // Innermost-enclosing wins: scan largest-start-first for a range that
        // contains the offset (procs don't nest, but `namespace eval` bodies
        // can wrap several, so this stays robust).  Returns the index into
        // `proc_body_ranges`, or `None` for the top-level sentinel scope.
        proc_body_ranges.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        let mut dispatch_counts: FxHashMap<(String, String), usize> = FxHashMap::default();
        for site in &sites {
            let idx = w307_enclosing_idx(&proc_body_ranges, site.cmd_span.start());
            let qname = idx.map_or(W307_TOP_SCOPE, |i| proc_body_ranges[i].2.as_str());
            *dispatch_counts
                .entry((qname.to_owned(), site.var_name.clone()))
                .or_insert(0) += 1;
        }
        // Per-scope tainted var names — any tainted SSA version of a name
        // disqualifies it from dispatcher-suppression.
        let tainted_by_scope = build_tainted_by_scope(cu);

        let w307_ctx = W307Ctx {
            known: &known,
            all_constsets: &all_constsets,
            func_ranges: &func_ranges,
            fu_by_qname: &fu_by_qname,
            factory_object_ranges: &factory_object_ranges,
            snit_var_ranges: &snit_var_ranges,
            proc_body_ranges: &proc_body_ranges,
            dispatch_counts: &dispatch_counts,
            tainted_by_scope: &tainted_by_scope,
        };

        // Collected rather than pushed in the loop: `w307_ctx` borrows out of
        // `self.result`, so the per-site decision has to run against `&self`.
        let emitted: Vec<super::types::Diagnostic> = sites
            .iter()
            .filter_map(|site| {
                self.diagnose_var_command_site(
                    site,
                    &all_object_types,
                    hierarchy.as_ref(),
                    &objdefined_vars,
                    &w307_ctx,
                )
            })
            .collect();
        self.result.diagnostics.extend(emitted);
        // Restore the sites list — snapshot/restore expects it
        // to round-trip independently of emission.
        self.var_command_sites = sites;

        // ``[cmd] method`` sites — W307/W308 on command-substitution heads.
        self.emit_cmd_command_diagnostics(&all_object_types, registry, hierarchy.as_ref());
        // ``Cls method`` sites — W308 on a class object.
        self.emit_class_command_diagnostics(hierarchy.as_ref());
        self.emit_helper_dispatch_diagnostics(hierarchy.as_ref());
        self.restore_local_classes(displaced);
    }

    /// The diagnostic one recorded dispatch site draws, if any — the body of
    /// [`Self::emit_var_command_diagnostics`]'s per-site loop, split out so
    /// the three mutually exclusive paths a site can take are visible as
    /// three arms rather than buried in a page of setup.
    ///
    /// Exactly one arm claims each site:
    ///
    /// * **self-dispatch** (`my <method>`) — the receiver is the
    ///   enclosing object, so it is neither a variable nor a resolvable
    ///   command name and W307's "non-literal command name" question never
    ///   arises. This arm always consumes the site;
    /// * **W308** — the receiver's class is known, so the method word is
    ///   validated against the hierarchy;
    /// * **W307** — no usable object type, and the head could not be proved
    ///   to reach a finite set of known command names.
    fn diagnose_var_command_site(
        &self,
        site: &crate::analyser::state::VarCommandSite,
        all_object_types: &HashMap<String, HashSet<String>>,
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
        objdefined_vars: &HashSet<String>,
        w307_ctx: &W307Ctx<'_>,
    ) -> Option<super::types::Diagnostic> {
        if site.receiver == crate::analyser::state::DispatchReceiver::SelfDispatch {
            return self.w308_for_self_dispatch(site, hierarchy);
        }

        let last_set = (site.receiver == crate::analyser::state::DispatchReceiver::Variable)
            .then(|| {
                let facts = &self.result.object_handle_facts;
                facts.set_before(site.cmd_span.start(), &site.var_name)
            })
            .flatten();
        let mut live_classes = self.live_classes_at_dispatch(all_object_types, site);
        if let Some((set, is_only)) = last_set
            && !live_classes.is_empty()
        {
            // The classes of the other sets say nothing about this value.
            if set.classes.is_empty() && !is_only {
                return None;
            }
            live_classes.extend(
                set.classes
                    .iter()
                    .map(|class| self.recorded_class_name(class)),
            );
        }
        let head = site.cmd_span.start() as usize;
        let is_expanded = [head, head + 3].iter().any(|&end| {
            self.source
                .get(..end)
                .is_some_and(|text| text.ends_with("{*}"))
        });
        if site.receiver == crate::analyser::state::DispatchReceiver::Variable
            && last_set.map_or_else(
                || self.result.object_handle_facts.can_be_empty("$"),
                |(set, _)| set.can_be_empty,
            )
            && !live_classes.is_empty()
            && self.empty_head_runs(is_expanded, site.method_name.as_deref())
        {
            return None;
        }
        let is_result = last_set.is_none_or(|(set, _)| set.is_result);
        if is_result
            && live_classes
                .iter()
                .any(|class| self.is_unsure_result(class))
        {
            return None;
        }
        self.add_classes_made_again(&mut live_classes);
        if !live_classes.is_empty() {
            let diag = self
                .w308_for_object_var(site, &live_classes, hierarchy, objdefined_vars)
                .or_else(|| {
                    self.property_option_diagnostic(site, &live_classes, hierarchy, objdefined_vars)
                })?;
            return Some(if is_result {
                self.with_result_subject(diag, &live_classes)
            } else {
                diag
            });
        }

        // A named receiver already supplies a literal command word.
        if site.receiver == crate::analyser::state::DispatchReceiver::InstanceCommand {
            return None;
        }

        (!self.w307_site_suppressed(site, w307_ctx)).then(|| {
            crate::analyser::types::Diagnostic::new(
                DiagCode::W307,
                site.cmd_span,
                "Non-literal command name — cannot statically analyse".to_string(),
                Severity::Warning,
            )
        })
    }

    /// Whether `site` is a `[cmd]::method` namespaced-ensemble dispatch
    /// (FP-OBJ-07): a command-substitution head composed with a literal
    /// `::method` tail.
    ///
    /// The literal tail is static method-name evidence — the dispatch is
    /// well-formed, with only the namespace prefix computed at run time — so
    /// W307 must not fire. A bare `[cmd] arg` dispatch with no `::method`
    /// tail has no such evidence and still fires.
    fn is_namespaced_ensemble_dispatch(
        &self,
        site: &crate::analyser::state::CmdCommandSite,
    ) -> bool {
        let start = site.cmd_span.start() as usize;
        let end = (site.cmd_span.end() as usize).min(self.source.len());
        let Some(word) = self.source.get(start..end) else {
            return false;
        };
        if !word.starts_with('[') {
            return false;
        }
        let Some(sep) = word.find("]::") else {
            return false;
        };
        let tail = &word[sep + 3..];
        !tail.is_empty()
            && tail
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == ':')
    }

    /// Emit W307/W308 for `[cmd] method` command-substitution dispatch sites.
    ///
    /// W307 fires only when the inner command's return type is unknown AND the
    /// call isn't an OO self-dispatch (`my` / `self`).  When the return type is
    /// a known class, the method is validated against the hierarchy and W308 is
    /// emitted instead.  Restores `cmd_command_sites` on exit.
    #[allow(
        clippy::too_many_lines,
        reason = "the diagnostic's closely coupled dispatch and type-validation cases share one restored-site lifecycle"
    )]
    fn emit_cmd_command_diagnostics(
        &mut self,
        all_object_types: &HashMap<String, HashSet<String>>,
        registry: &tcl_registry::CommandRegistry,
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
    ) {
        let cmd_sites = std::mem::take(&mut self.cmd_command_sites);
        // The walk below takes `&mut self`, so this analysis's own registry
        // is held as a handle rather than re-borrowed from `self` per site.
        let attached = self.registry.clone();
        let attached = attached.as_deref();
        for site in &cmd_sites {
            if self.is_namespaced_ensemble_dispatch(site) {
                continue;
            }
            // No blanket `in_method` suppression: an in-method `[cmd] method`
            // dispatch must earn its silence from a positive signal (a known
            // OBJECT return type, or `my`/`self` self-dispatch resolving to a
            // method that returns an object).
            //
            // Parse the command-substitution text into
            // ``head ?args...``.  ``cmd_text`` is what the
            // analyser captured from
            // ``SourceMap::token_text``; the leading ``[`` /
            // trailing ``]`` are stripped already because
            // ``content_offset`` skipped them.
            let inner = site.cmd_text.trim();
            let inner = inner
                .strip_prefix('[')
                .map_or(inner, str::trim)
                .strip_suffix(']')
                .map_or(inner, str::trim);
            let mut parts = inner.split_whitespace();
            let Some(head) = parts.next() else {
                continue;
            };
            let arg_strs: Vec<&str> = parts.collect();

            // OO self-dispatch (`my <method>` / `self <method>`): by default
            // the return is treated as an object handle (suppress).  But when
            // the dispatched method resolves in the enclosing class and its
            // body is a simple `return <literal>`, the result is a plain
            // string, not an object — so the *outer* dispatch fires W307.
            // `my <method>` (self-dispatch) and `self <subcommand>`
            // (introspection) both return something the analyser treats as an
            // object handle by default. Both kinds come from the registry;
            // `next`/`nextto` are deliberately *not* included — they return
            // the next implementation's result, not a handle.
            if attached
                .and_then(|r| r.method_dispatch_keyword(head))
                .is_some_and(|kind| {
                    matches!(
                        kind,
                        tcl_registry::MethodDispatchKind::SelfDispatch
                            | tcl_registry::MethodDispatchKind::Introspection
                    )
                })
            {
                let returns_literal = arg_strs.first().is_some_and(|method| {
                    self.oo_self_method_returns_literal(site.cmd_span.start(), method)
                });
                if returns_literal {
                    self.result
                        .diagnostics
                        .push(crate::analyser::types::Diagnostic::new(
                            DiagCode::W307,
                            site.cmd_span,
                            "Non-literal command name — cannot statically analyse".to_string(),
                            Severity::Warning,
                        ));
                    continue;
                }
                // `[self]` / `[self object]` is not just *some* self-dispatch
                // or introspection call whose return type happens to be
                // unknowable — the registry (`is_self_receiver_call`)
                // says this exact head/arg pair denotes the *current*
                // receiver, the same target `my <method>` dispatches on. So
                // the outer method word is validated against the enclosing
                // class (W308) instead of falling through as an opaque
                // object handle of unresolvable class.
                if attached
                    .is_some_and(|r| r.is_self_receiver_call(head, arg_strs.first().copied()))
                    && let Some(diag) = self.w308_for_self_receiver(site, hierarchy)
                {
                    self.result.diagnostics.push(diag);
                }
                continue;
            }

            if Self::expanded_head_builds_prefix(site, head, &arg_strs, registry) {
                continue;
            }
            let mut ret_type =
                self.cmd_head_return_type(head, &arg_strs, site.cmd_span.start(), registry);
            if !(ret_type.kind() == crate::types::TypeKind::Known
                && matches!(ret_type.tcl_type(), Some(tcl_registry::TclType::Object)))
            {
                match self.method_call_result(
                    (head, &arg_strs, site.cmd_span.start()),
                    registry,
                    all_object_types,
                    hierarchy,
                ) {
                    method_result::MethodCallResult::Object(class_q) => {
                        ret_type = crate::types::TypeLattice::object_of(class_q);
                    }
                    method_result::MethodCallResult::Unknown => continue,
                    method_result::MethodCallResult::NotAMethodCall => {}
                }
            }

            // ``Object`` return type — suppress W307; if the
            // class is known, validate the method (W308), and a dispatch
            // with *no* method word at all is the unconditional `TclOO`
            // "wrong # args" failure (E001).
            let is_object = ret_type.kind() == crate::types::TypeKind::Known
                && matches!(ret_type.tcl_type(), Some(tcl_registry::TclType::Object));
            if is_object {
                if site.method_name.is_none() {
                    if let Some(diag) = self.e001_for_bare_cmd_dispatch(site, ret_type.class_name())
                    {
                        self.result.diagnostics.push(diag);
                    }
                    continue;
                }
                if !self.disabled_diagnostics.contains("W308")
                    && let (Some(method), Some(class_name)) =
                        (site.method_name.as_ref(), ret_type.class_name().as_ref())
                {
                    let cls_qn = self.canonicalise_class_name(class_name);
                    let is_result = !arg_strs
                        .first()
                        .is_some_and(|word| registry.is_manufacturer_method(word));
                    if self.class_record_postdates(&cls_qn, site.cmd_span.start())
                        || is_result && self.is_unsure_result(&cls_qn)
                        || self
                            .result
                            .object_handle_facts
                            .can_be_empty(&format!("[{inner}]"))
                            && self.empty_head_runs(site.head_expanded, Some(method))
                    {
                        continue;
                    }
                    let cd = self.result.all_classes.get(&cls_qn).cloned();
                    // `[Dog new] m` dispatches through the produced object's
                    // own command, so only its exported surface is reachable.
                    let words = self.method_argument_words(site.cmd_span.start());
                    if let Some(hierarchy) = hierarchy
                        && let Some(diag) =
                            self.class_property_diagnostic(&words, (&cls_qn, method), hierarchy)
                    {
                        self.result.diagnostics.push(diag);
                    }
                    let verdict = self.validate_method_on_class(
                        &cls_qn,
                        method,
                        cd.as_ref(),
                        hierarchy,
                        (
                            tcl_registry::definer::MethodReach::ObjectCommand,
                            ReceiverKind::Instance,
                        ),
                    );
                    if verdict.is_ok()
                        && let Some(diag) =
                            self.new_object_arity_diagnostic(site, method, &cls_qn, hierarchy)
                    {
                        self.result.diagnostics.push(diag);
                    }
                    if let Err(hidden) = verdict
                        && Self::method_word_is_literal(method)
                        && !self.a_nearer_class_answers(
                            (head, site.cmd_span.start()),
                            &cls_qn,
                            method,
                            hierarchy,
                        )
                    {
                        let w308_site = W308DiagnosticSite {
                            reach: tcl_registry::definer::MethodReach::ObjectCommand,
                            receiver: ReceiverKind::Instance,
                            method_span: site.method_span,
                            cmd_span: site.cmd_span,
                        };
                        let diag = match hidden {
                            Some(why) => Self::w308_hidden(method, &why, w308_site),
                            None => self.w308_diagnostic(
                                method,
                                class_name,
                                &[cls_qn.as_str()],
                                hierarchy,
                                w308_site,
                            ),
                        };
                        let diag = self.with_result_subject(diag, is_result.then_some(&cls_qn));
                        self.result.diagnostics.push(diag);
                    }
                }
                continue;
            }

            // `[C new]` where `C` was destroyed and may exist again: nothing
            // types the object, but the class name was readable.
            let class_may_be_back = self
                .command_written_at(site.cmd_span.start() + 1)
                .and_then(|command| command.texts.into_iter().next())
                .is_some_and(|head| {
                    let class = self.canonicalise_class_name(&head);
                    self.result.all_classes.contains_key(&class)
                        && self.retired_name_may_be_back(&class, site.cmd_span.start())
                });
            if class_may_be_back {
                continue;
            }

            // Type is unknown — emit W307 (only the emit-half
            // for the residual unknown-type case).
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::W307,
                    site.cmd_span,
                    "Non-literal command name — cannot statically analyse".to_string(),
                    Severity::Warning,
                ));
        }
        self.cmd_command_sites = cmd_sites;
    }

    /// W308 for a `[self]` / `[self object]` dispatch head confirmed by
    /// [`tcl_registry::CommandRegistry::is_self_receiver_call`] — the
    /// receiver is the *enclosing* class, found via
    /// [`Self::enclosing_class_at_offset`], exactly as a bareword `my
    /// <method>` dispatch's target is.
    ///
    /// The substitution yields the object's own **command**, so it reaches
    /// only exported methods —
    /// [`MethodReach::ObjectCommand`](tcl_registry::definer::MethodReach::ObjectCommand),
    /// not `SelfDispatch`. tclsh 9.0.4 and 8.6.16 agree: `[self] varname v`
    /// fails with `unknown method "varname"` where `my varname v` succeeds.
    fn w308_for_self_receiver(
        &self,
        site: &crate::analyser::state::CmdCommandSite,
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
    ) -> Option<super::types::Diagnostic> {
        let method = site.method_name.as_deref()?;
        let reach = tcl_registry::definer::MethodReach::ObjectCommand;
        self.w308_for_enclosing_receiver(method, site.method_span, site.cmd_span, reach, hierarchy)
            .or_else(|| {
                if site.has_expand {
                    return None;
                }
                let receiver = format!("[{}]", substitution_inner(&site.cmd_text));
                let call = MethodCall {
                    receiver: &receiver,
                    argc: site.argc,
                    cmd_span: site.cmd_span,
                };
                self.self_dispatch_arity_diagnostic(call, method, reach, hierarchy)
            })
    }

    /// W308 for a bareword **self-dispatch keyword** head — `my <method>`,
    /// the commonest same-object spelling in `TclOO`.
    ///
    /// The receiver is the same enclosing object `[self]` names, so the
    /// class lookup is shared with [`Self::w308_for_self_receiver`]; what
    /// differs is the reach. `my` bypasses export filtering, so it can call
    /// `oo::object`'s unexported members — which is why `my variable v` and
    /// `my varname v`, both idiomatic, must stay silent while `$obj
    /// variable v` does not.
    ///
    /// When the method resolves, its argument count is checked as well
    /// (#2605, [`Self::self_dispatch_arity_diagnostic`]); so is `[self] m`'s.
    fn w308_for_self_dispatch(
        &self,
        site: &crate::analyser::state::VarCommandSite,
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
    ) -> Option<super::types::Diagnostic> {
        if self.self_dispatch_keyword_disturbed(&site.var_name) {
            return None;
        }
        let method = site.method_name.as_deref()?;
        let reach = tcl_registry::definer::MethodReach::SelfDispatch;
        self.w308_for_enclosing_receiver(method, site.method_span, site.cmd_span, reach, hierarchy)
            .or_else(|| {
                if site.has_expand {
                    return None;
                }
                let call = MethodCall::of_site(site);
                self.self_dispatch_arity_diagnostic(call, method, reach, hierarchy)
            })
    }

    /// Whether this document renames, aliases, deletes or shadows the
    /// self-dispatch keyword `head` anywhere — in which case a bare `my`
    /// may not be `TclOO`'s dispatcher at all and every conclusion about
    /// the word after it is unfounded, so W308 abstains.
    ///
    /// `rename my mine`, `interp alias {} my {} …`, `rename my {}`, and a
    /// user `proc my {…}` all qualify. Asked here rather than in the walker
    /// because it is **order-independent by design**: a `rename` written
    /// *after* the method body still governs, since the body only runs
    /// later, and a `proc my` in a deferred fragment is invisible to the
    /// walk that records the site. Post-walk, every table is complete and
    /// the answer is the same on the whole-file and per-item paths.
    ///
    /// Deliberately coarse — "disturbed anywhere" rather than "disturbed
    /// before this offset". Modelling which redefinition wins at each
    /// offset would buy back warnings only in files that redefine a core
    /// `TclOO` keyword, and would risk a confident wrong answer in exactly
    /// the files least able to afford one.
    ///
    /// Both spellings are checked, since each table keys bare or
    /// `::`-qualified depending on how the disturbing command was written.
    fn self_dispatch_keyword_disturbed(&self, head: &str) -> bool {
        let bare = head.trim_start_matches("::");
        self.command_name_disturbed(head)
            || self.result.all_classes.contains_key(bare)
            || self.result.all_classes.contains_key(&format!("::{bare}"))
    }

    /// The shared body of the two "the receiver is the object whose method
    /// body encloses this call" W308 checks — `[self] <method>` and bareword
    /// `my <method>`.
    ///
    /// Unlike the `Object`-return-type path, the class here is never
    /// *inferred* from a type lattice: the registry says the head denotes
    /// the current object outright, so the only question is which class's
    /// body the offset falls in.
    ///
    /// # What abstains, and why that is the right answer
    ///
    /// * **No enclosing class** — a top-level `my`, a `my` inside a plain
    ///   `proc`, or one inside an `oo::define` / `oo::objdefine` body whose
    ///   members are not folded into a recorded `ClassDef`. There is no
    ///   receiver to check against, and guessing at one would invent errors
    ///   in code that runs fine.
    /// * **A non-literal method word** (`my $action`, `my get$suffix`) —
    ///   the name dispatched is computed at run time, so no static method
    ///   set can contradict it ([`Self::method_word_is_literal`]).
    /// * **An unprovable method set** — a `mixin` or `superclass` outside
    ///   the local index, a class manufactured by an unreadable metaclass,
    ///   or a body that installs members reflectively. Handled inside
    ///   [`Self::validate_method_on_class`] via
    ///   [`Self::method_set_unknowable`], so a dynamically-extended class
    ///   never draws this warning.
    /// * **An `unknown` handler** anywhere in the MRO — every unresolved
    ///   name is then legal by construction.
    /// * **A template method, on `my` dispatch only** — the method resolves
    ///   nowhere on the enclosing class's MRO but a known subclass defines
    ///   it ([`ClassHierarchy::subclass_provides_method`](super::class_hierarchy::ClassHierarchy::subclass_provides_method)).
    ///   `my` late-binds on the actual receiver — always a
    ///   subclass instance when the base is abstract — and reaches
    ///   unexported members, so the call is the deliberate pattern, not a
    ///   typo.  `[self] M` keeps the warning: it dispatches through the
    ///   object's command, where an unexported subclass method really is
    ///   unreachable.
    ///
    /// A `forward`ed method needs no carve-out: `forward NAME …` records a
    /// real member under `NAME`, so `my NAME` resolves through the ordinary
    /// member tables. Nor do inherited methods, which the MRO lookup finds.
    ///
    /// `None` when the method resolves, when any of the above abstains, or
    /// when the diagnostic is disabled.
    fn w308_for_enclosing_receiver(
        &self,
        method: &str,
        method_span: Option<tcl_lexer::Span>,
        cmd_span: tcl_lexer::Span,
        reach: tcl_registry::definer::MethodReach,
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
    ) -> Option<super::types::Diagnostic> {
        if self.disabled_diagnostics.contains("W308") {
            return None;
        }
        if !Self::method_word_is_literal(method) {
            return None;
        }
        if self.site_in_child_interp(cmd_span.start()) {
            return None;
        }
        let class_def = self.enclosing_class_at_offset(cmd_span.start())?;
        let cls_qn = class_def.qualified_name.as_str();
        // In a `self method` the receiver is the class, `self forward` included.
        let at = cmd_span.start();
        if class_def.class_forwards.iter().any(|name| name == method)
            && (class_def.class_methods.values())
                .any(|body| body.body_span.start() <= at && at < body.body_span.end())
        {
            return None;
        }
        let Err(hidden) = self.validate_method_on_class(
            cls_qn,
            method,
            Some(class_def),
            hierarchy,
            (reach, ReceiverKind::Either),
        ) else {
            return None;
        };
        // Template-method pattern: a base-class body calling
        // `my M` where `M` is written only by subclasses runs fine — `my`
        // late-binds on the actual receiver, always a subclass instance,
        // and bypasses export filtering.  A known defining subclass is the
        // evidence; with none anywhere in the index the warning stands.
        // `SelfDispatch` only: `[self] M` goes through the object's own
        // command, where an unexported subclass method really is
        // unreachable (tclsh 9.0.4: `[self] varname v` fails where
        // `my varname v` succeeds — same reach split as the doc above).
        if reach == tcl_registry::definer::MethodReach::SelfDispatch
            && (hierarchy.is_some_and(|h| h.subclass_provides_method(cls_qn, method))
                || self.workspace_subclass_methods.as_ref().is_some_and(|m| {
                    m.get(cls_qn)
                        .is_some_and(|provided| provided.contains(method))
                }))
        {
            return None;
        }
        let w308_site = W308DiagnosticSite {
            reach,
            receiver: ReceiverKind::Either,
            method_span,
            cmd_span,
        };
        Some(match hidden {
            Some(why) => Self::w308_hidden(method, &why, w308_site),
            None => self.w308_diagnostic(method, cls_qn, &[cls_qn], hierarchy, w308_site),
        })
    }

    /// Whether a recorded method word is a **literal** name the static
    /// method set can actually contradict.
    ///
    /// A word carrying a variable or command substitution (`$action`,
    /// `get$suffix`, `[pick]`) or a `{*}` expansion names something chosen
    /// at run time; "unknown method" is not a claim any static table is
    /// entitled to make about it. The recorded text is the reconstructed
    /// word, in which the walker re-brackets a substitution (`${x}` /
    /// `[…]`), so testing for the introducers covers both the written and
    /// the reconstructed spelling.
    ///
    /// Shared by every W308 emitter so a fix on one path cannot leave
    /// another false-positiving on the same input.
    fn method_word_is_literal(method: &str) -> bool {
        !method.is_empty() && !method.contains(['$', '[']) && !method.contains("{*}")
    }

    /// The type a `[head args…]` command-substitution head produces, for the
    /// `[cmd] method` dispatch checks.
    ///
    /// `[Dog new]` / `[Dog create name]` produce an Object whose class is
    /// `Dog` — the registry lookup for a bare class name returns Overdefined
    /// (the class isn't a built-in command), so the constructor pattern is
    /// recognised against the analyser's own class set, including a class
    /// reached through `rename` / `interp alias` indirection
    /// and excluding one renamed or deleted away with no re-establishment.
    /// A user factory proc the object-type lattice proved
    /// object-returning (`ObjectHandleFacts::returns_object`) types the head
    /// from the same fact the navigation consumers read — keeping
    /// `[make] bark` off the W307 path and giving the bare `[make]` case its
    /// E001.  Everything else falls back to the
    /// registry's return type for built-ins (Overdefined for unknown
    /// commands).
    fn cmd_head_return_type(
        &self,
        head: &str,
        arg_strs: &[&str],
        off: u32,
        registry: &tcl_registry::CommandRegistry,
    ) -> crate::types::TypeLattice {
        let mut class_qn = self.canonicalise_class_name(head);
        let mut head_is_known_class =
            self.class_live_for_call(&class_qn, off) || self.class_live_for_call(head, off);
        if !head_is_known_class
            && let Some(reached) = self.class_reachable_by_indirection(head, off)
        {
            class_qn = reached;
            head_is_known_class = true;
        }
        let is_constructor_call = head_is_known_class
            && arg_strs
                .first()
                .is_some_and(|word| self.class_command_constructs_with(&class_qn, word));
        if is_constructor_call {
            return crate::types::TypeLattice::object_of(class_qn);
        }
        if let Some(factory_class) = self
            .result
            .object_handle_facts
            .returns_object
            .get(&format!("::{}", head.trim_start_matches("::")))
        {
            return crate::types::TypeLattice::object_of(factory_class.clone());
        }
        if arg_strs
            .first()
            .is_some_and(|word| registry.exported_manufacturer_method(head, word).is_some())
            && self.registry_class_methods(head).is_some()
            && let Some(class) = registry.object_class(head)
        {
            return crate::types::TypeLattice::object_of(class.class_name.to_owned());
        }
        // The constructor case is handled above using the analyser's
        // authoritative class set, so the registry fallback only needs to
        // recognise registered built-ins — pass an empty class set / root
        // namespace.
        crate::type_infer::return_type_for_command(
            registry,
            head,
            arg_strs,
            &std::collections::HashSet::new(),
            "::",
        )
    }

    /// W250 — instantiating an `oo::abstract` class.
    ///
    /// `TclOO`'s `oo::abstract` removes `new` / `create` from the class, so
    /// `AbstractClass new` / `AbstractClass create obj` is a runtime error.
    /// Flags the direct-call shape (`Foo new …`) and the assignment shape
    /// (`set o [Foo new …]`) where `Foo` resolves to a locally-known
    /// abstract class.  Sound: only fires on a class whose recorded
    /// metaclass is `oo::abstract` (never on the `oo::abstract create Foo`
    /// definition itself, whose command word is the metaclass, not `Foo`).
    pub(super) fn emit_abstract_instantiation_diagnostics(
        &mut self,
        cu: &crate::compilation_unit::CompilationUnit,
    ) {
        use crate::ir::Statement;
        if self.disabled_diagnostics.contains("W250") {
            return;
        }
        let is_abstract_class = |name: &str| -> bool {
            let q = self.canonicalise_class_name(name);
            let Some(cd) = self
                .result
                .all_classes
                .get(&q)
                .or_else(|| self.result.all_classes.get(name))
            else {
                return false;
            };
            let direct = self
                .registry
                .as_deref()
                .and_then(|registry| registry.get(&cd.metaclass));
            if direct.is_some_and(|spec| {
                spec.traits
                    .contains(tcl_registry::Traits::ABSTRACT_CLASS_FACTORY)
            }) {
                return true;
            }
            self.metaclass_def(&cd.qualified_name)
                .and_then(|meta| meta.factory.as_ref())
                .and_then(|factory| {
                    self.registry
                        .as_deref()
                        .and_then(|registry| registry.get(&factory.root_metaclass))
                })
                .is_some_and(|spec| {
                    spec.traits
                        .contains(tcl_registry::Traits::ABSTRACT_CLASS_FACTORY)
                })
        };
        let any_abstract = self
            .result
            .all_classes
            .keys()
            .any(|name| is_abstract_class(name));
        if !any_abstract {
            return;
        }
        let is_forbidden_manufacturer = |class: &str, sub: Option<&String>| {
            is_abstract_class(class)
                && sub.is_some_and(|word| {
                    let q = self.canonicalise_class_name(class);
                    self.class_definer_grammar(&q)
                        .is_some_and(|grammar| grammar.manufacturer(word).is_some())
                })
        };
        let config = self.lexer_config();
        let mut diags: Vec<super::types::Diagnostic> = Vec::new();
        let mut flag = |span: tcl_lexer::Span, class: &str| {
            diags.push(crate::analyser::types::Diagnostic::new(
                DiagCode::W250,
                span,
                format!("Instantiating abstract class '{class}' — use a concrete subclass"),
                super::types::Severity::Warning,
            ));
        };
        let units = std::iter::once(&cu.top_level)
            .chain(cu.procedures.values())
            .chain(cu.methods.values());
        for fu in units {
            for block in fu.cfg.blocks.values() {
                for stmt in &block.statements {
                    match stmt {
                        // `Foo new …` / `Foo create obj …`
                        Statement::Call {
                            command,
                            args,
                            span,
                            ..
                        }
                        | Statement::Barrier {
                            command,
                            args,
                            span,
                            ..
                        } if is_forbidden_manufacturer(command, args.first()) => {
                            flag(*span, command);
                        }
                        // `set o [Foo new …]`
                        Statement::AssignValue { value, span, .. } => {
                            if let Some((head, cargs)) =
                                crate::value_shapes::parse_command_substitution_with_config(
                                    value.trim(),
                                    config,
                                )
                                && is_forbidden_manufacturer(&head, cargs.first())
                            {
                                flag(*span, &head);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        self.result.diagnostics.extend(diags);
    }

    /// Emit a command reference for each proc-name **literal**
    /// held as a dispatch-table value, provided the table is actually
    /// *consumed* by a `$table(...)` / `[dict get $table …]` dispatch site
    /// this pass walks (the W307 shapes).  The reference anchors at the
    /// literal value token itself — the span **is** the written command name,
    /// so rename may rewrite the table entry, keeping the dispatch alive.
    /// Values with no recoverable span (pure SCCP folds, e.g. through
    /// `string map`) abstain, as does an unconsumed table (a config array
    /// whose values merely look like command names must not gain phantom
    /// references).
    pub(super) fn emit_dispatch_table_command_references(
        &mut self,
        cu: &crate::compilation_unit::CompilationUnit,
    ) {
        let base_of = |name: &str| name.split('(').next().unwrap_or(name).to_owned();
        let config = self.lexer_config();
        // The consumption gate: every variable base a dispatch site reads.
        // A self-dispatch head (`my`) reads no variable at all — its
        // `var_name` is the keyword — so it consumes nothing and is skipped,
        // lest a table held in a variable that happens to be *called* `my`
        // be treated as consumed by it.
        let mut consumed: HashSet<String> = self
            .var_command_sites
            .iter()
            .filter(|s| s.receiver != crate::analyser::state::DispatchReceiver::SelfDispatch)
            .map(|s| base_of(&s.var_name))
            .collect();
        for site in &self.cmd_command_sites {
            // `[dict get $table $k]`-shaped heads: any `$base` mentioned in
            // the substitution counts as consumed.
            let text = site.cmd_text.as_str();
            for (dollar, _) in text.match_indices('$') {
                let Some(extent) = tcl_lexer::var_ref_extent(text.as_bytes(), dollar, config)
                else {
                    continue;
                };
                let base = extent.name_in(text);
                if !base.is_empty() {
                    consumed.insert(base_of(base));
                }
            }
        }
        if consumed.is_empty() {
            return;
        }
        let harvested = harvest_table_command_value_spans(cu, &self.source);
        if harvested.is_empty() {
            return;
        }
        let mut seen_spans: HashSet<(u32, u32)> = self
            .result
            .command_invocations
            .iter()
            .map(|i| (i.range.start(), i.range.end()))
            .collect();
        let mut new_invocations = Vec::new();
        for (base, value, span) in harvested {
            if !consumed.contains(&base) || crate::naming::is_dynamic_word(&value) {
                continue;
            }
            if !seen_spans.insert((span.start(), span.end())) {
                continue;
            }
            let ns = crate::analyser::scope::command_resolution_namespace_at(
                &self.result.global_scope,
                span.start(),
            );
            // A candidate must still be *live* at this dispatch-table
            // entry's own position — renamed or deleted away with no
            // later re-establishment must not synthesise a phantom
            // reference — the same question `unresolved.rs`'s W123 pass
            // answers via `fact_live_for_call`, reused here rather than
            // reimplemented.
            let known = |qualified: &str| {
                self.result.all_procs.get(qualified).is_some_and(|p| {
                    self.fact_live_for_call(qualified, p.name_span.start(), span.start())
                }) || self.result.all_classes.get(qualified).is_some_and(|c| {
                    self.fact_live_for_call(qualified, c.name_span.start(), span.start())
                })
            };
            let Some(winner) =
                crate::naming::resolve_command_with::<&str, _>(&ns, &[], &value, known)
            else {
                continue;
            };
            new_invocations.push(crate::signature_scan::types::SignatureCommandInvocation {
                name: value.clone(),
                range: span,
                resolved_qualified_name: Some(winner),
                resolved_user_definition: true,
                resolution_candidates: crate::naming::bareword_resolution_candidates(&ns, &value),
                argc: None,
                callback_arity: None,
                callback_baked_args: 0,
                indirect: false,
                rename_safe: true,
                existence_probe: false,
                is_mathfunc_call: false,
                ensemble_dispatch: None,
                subcommand_word: None,
                command_end: None,
            });
        }
        self.result.command_invocations.extend(new_invocations);
    }

    /// Resolve a possibly-bare class name to its fully-qualified form keyed
    /// in `result.all_classes` — the shared call-site resolver
    /// ([`super::class_hierarchy::resolve_written_class_name`]), so this
    /// keying can never diverge from the LSP's.  Falls back to the
    /// written name on a miss (callers treat an unkeyed class as external).
    fn canonicalise_class_name(&self, name: &str) -> String {
        super::class_hierarchy::resolve_written_class_name(name, &self.result.all_classes)
            .unwrap_or_else(|| name.to_string())
    }

    /// Whether `head` at `at` can also name another class than `class`, one of
    /// the namespace there, and that one has `method`.
    fn a_nearer_class_answers(
        &self,
        (head, at): (&str, u32),
        class: &str,
        method: &str,
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
    ) -> bool {
        let namespace =
            crate::analyser::scope::command_resolution_namespace_at(&self.result.global_scope, at);
        crate::naming::bareword_resolution_candidates(&namespace, head)
            .iter()
            .filter(|name| *name != class)
            .filter_map(|name| Some((name, self.result.all_classes.get(name)?)))
            .any(|(name, definition)| {
                self.validate_method_on_class(
                    name,
                    method,
                    Some(definition),
                    hierarchy,
                    (
                        tcl_registry::definer::MethodReach::ObjectCommand,
                        ReceiverKind::Instance,
                    ),
                )
                .is_ok()
            })
    }

    /// Decide whether `method` is callable on `class_name` through a
    /// dispatch of the given `reach`, consulting the class hierarchy, the
    /// class's local method tables, and the class system's own built-in
    /// object methods.
    ///
    /// A method is OK when the class's MRO produces a concrete provider, or
    /// the class is external (no local `ClassDef`), or the method is one the
    /// *class system itself* supplies (see
    /// [`Self::builtin_object_method_reachable`]), or the class declares an
    /// `unknown` method, or the class extends or mixes in an external class
    /// we can't introspect.
    ///
    /// `reach` matters only for the built-in set, and it is the difference
    /// between a true positive and a false one: `my variable v` reaches
    /// `oo::object`'s unexported `variable`, while `$obj variable v` and
    /// `[self] variable v` do not and really are errors.
    fn validate_method_on_class(
        &self,
        class_name: &str,
        method: &str,
        cd: Option<&super::types::ClassDef>,
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
        (reach, receiver): (tcl_registry::definer::MethodReach, ReceiverKind),
    ) -> Result<(), Option<visibility::HiddenMethod>> {
        if self.method_on_class_found(class_name, method, cd, hierarchy, (reach, receiver)) {
            return Ok(());
        }
        // Declared but not callable from here (#2604): unexported through
        // the object's command, or `private` outside its own class.
        Err(hierarchy.and_then(|h| {
            self.hidden_method(
                class_name,
                method,
                h,
                reach,
                super::class_hierarchy::MethodBucket::Instance,
            )
        }))
    }

    /// The `bool` half of [`Self::validate_method_on_class`]: whether the
    /// method is callable, or W308 must abstain.
    fn method_on_class_found(
        &self,
        class_name: &str,
        method: &str,
        cd: Option<&super::types::ClassDef>,
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
        (reach, receiver): (tcl_registry::definer::MethodReach, ReceiverKind),
    ) -> bool {
        let hidden = hierarchy.and_then(|h| {
            self.hidden_method(
                class_name,
                method,
                h,
                reach,
                super::class_hierarchy::MethodBucket::Instance,
            )
        });
        if hidden.is_none()
            && hierarchy.is_some_and(|h| h.method_target(class_name, method).is_some())
        {
            return true;
        }
        let Some(cd) = cd else {
            // External class — can't validate unless the registry lists it.
            return self
                .registry_class_methods(class_name)
                .is_none_or(|methods| methods.iter().any(|known| known.name == method));
        };
        if self
            .inherited_registry_method(class_name, method, hierarchy)
            .is_some()
        {
            return true;
        }
        if hidden.is_none()
            && (cd.methods.contains_key(method) || cd.class_methods.contains_key(method))
        {
            return true;
        }
        if self.builtin_object_method_reachable(cd, method, reach, receiver, hierarchy) {
            return true;
        }
        // A method the class system generates from declared properties —
        // written by no `method` body, so neither the member tables nor the
        // MRO above can see it.
        if hierarchy
            .is_some_and(|h| h.is_property_accessor(self.registry.as_deref(), class_name, method))
        {
            return true;
        }
        if let Some(fallback) = self
            .class_definer_grammar(class_name)
            .and_then(|grammar| grammar.unknown_dispatch_method)
        {
            if cd.methods.contains_key(fallback) {
                return true;
            }
            if hierarchy.is_some_and(|h| h.method_target(class_name, fallback).is_some()) {
                return true;
            }
        }
        if self
            .class_definer_grammar(class_name)
            .is_some_and(|grammar| grammar.dynamic_method_dispatch)
        {
            return true;
        }
        // Unknowable method set (external base, opaque inheritance, or
        // reflectively-installed members) ⇒ skip W308.
        self.exports_unlisted_method(class_name, method, hierarchy)
            || self.method_set_unknowable(class_name, hierarchy, reach)
            || hierarchy.is_some_and(|hierarchy| {
                self.unread_definition_may_add(std::iter::once(class_name), method, hierarchy)
                    || self.unseen_definition_may_add(
                        Receivers::ObjectsOf(&[class_name]),
                        method,
                        hierarchy,
                    )
            })
    }

    /// Whether `method` is one `cd`'s **class system** gives every object,
    /// reachable by a dispatch of this `reach`.
    ///
    /// Registry data, not a name list here: the class's recorded metaclass
    /// is itself a definer command, whose
    /// [`DefinitionBodyGrammar`](tcl_registry::definer::DefinitionBodyGrammar)
    /// carries `builtin_object_methods` — so `TclOO` gets `oo::object`'s
    /// inherited surface, snit gets `configure` / `cget` / `info`, itcl gets
    /// its own, and a class system the registry gains later is covered
    /// without touching this function.
    ///
    /// # Receiver kind
    ///
    /// `new` / `create` are declared
    /// [`BuiltinMethodReceiver::ClassObject`](tcl_registry::definer::BuiltinMethodReceiver::ClassObject)
    /// and are absent from an instance (tclsh 8.6.18 / 9.0.4: `[C new] new`
    /// → `unknown method "new": must be destroy`), so a receiver known to be
    /// an [`ReceiverKind::Instance`] does not reach them — unless its class
    /// makes classes (an ancestor is a `TclOO` metaclass such as
    /// `oo::class`), when the instance *is* a class.  A receiver that may be
    /// either ([`ReceiverKind::Either`]) reaches both sets.
    ///
    /// # Deliberate abstentions
    ///
    /// * **`oo::configurable`'s `configure` is not in the shared `TclOO`
    ///   grammar**, because it is contributed by a specific metaclass rather
    ///   than by `oo::object` — every `TclOO` metaclass shares the one
    ///   grammar, so listing it here would hand it to plain `oo::class`
    ///   instances too, which really do fail with `unknown method
    ///   "configure"`. It rides on `oo::configurable`'s own
    ///   `TCLOO_CONFIGURABLE_GRAMMAR` instead, and is settled one level up in
    ///   [`Self::validate_method_on_class`] via
    ///   [`ClassHierarchy::is_property_accessor`](super::class_hierarchy::ClassHierarchy::is_property_accessor),
    ///   which asks the *metaclass command's* registry traits; a class that
    ///   inherits from an *unindexed* configurable base is covered by
    ///   [`Self::method_set_unknowable`].
    fn builtin_object_method_reachable(
        &self,
        cd: &super::types::ClassDef,
        method: &str,
        reach: tcl_registry::definer::MethodReach,
        receiver: ReceiverKind,
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
    ) -> bool {
        self.class_definer_grammar(&cd.qualified_name)
            .and_then(|grammar| grammar.builtin_object_method(method, reach))
            .is_some_and(|builtin| {
                self.builtin_on_receiver(builtin, &cd.qualified_name, receiver, hierarchy)
            })
    }

    /// Whether `builtin` is carried by a receiver of this kind whose class is
    /// `class_q` — see [`Self::builtin_object_method_reachable`]'s
    /// "Receiver kind".
    fn builtin_on_receiver(
        &self,
        builtin: &tcl_registry::definer::BuiltinObjectMethod,
        class_q: &str,
        receiver: ReceiverKind,
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
    ) -> bool {
        builtin.receiver == tcl_registry::definer::BuiltinMethodReceiver::AnyObject
            || receiver != ReceiverKind::Instance
            || self.instances_are_classes(class_q, hierarchy)
    }

    /// Whether an instance of `class_q` is itself a class: some ancestor on
    /// its MRO is a `TclOO` metaclass the registry knows (`oo::class`), as in
    /// `oo::class create Meta { superclass oo::class }`.  With no
    /// linearisation, the direct superclasses are asked.
    pub(super) fn instances_are_classes(
        &self,
        class_q: &str,
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
    ) -> bool {
        let registry = self.registry.as_deref();
        let is_meta = |name: &str| {
            !self.result.all_classes.contains_key(name)
                && super::validity::is_tcloo_metaclass(registry, name)
        };
        hierarchy
            .and_then(|h| h.mro_map.get(class_q))
            .is_some_and(|mro| mro.iter().any(|a| is_meta(a)))
            || self
                .result
                .all_classes
                .get(class_q)
                .is_some_and(|cd| cd.superclasses.iter().any(|s| is_meta(s)))
    }

    /// True when the callable method set of an instance of `class_q` cannot
    /// be enumerated from what the analyser recorded, so W308 must abstain
    /// rather than call a method missing.  Every class on the receiver's
    /// linearised MRO is asked, because each contributes to that set.  The
    /// reasons are all "the tables are a lower bound", never "this method
    /// does not exist":
    ///
    /// * an ancestor (superclass **or mixin**, at any depth) outside the
    ///   local class index, the `TclOO` roots in [`OO_BASE`] excepted;
    /// * [`ClassDef::inheritance_unknown`] — manufactured by a user
    ///   metaclass whose `create` override could not be read, so the
    ///   spliced superclass list itself is unknown;
    /// * [`ClassDef::member_set_incomplete`] — the class's own body installs
    ///   members reflectively;
    /// * an instance-side `filter` — a filter runs before method resolution
    ///   and need not call `next`, so an unknown method name can still
    ///   answer (tclsh 8.6.18 / 9.0.4: `filter f` with `f` returning a value
    ///   makes `$o zz` return it);
    /// * no linearisation at all (a superclass cycle).
    ///
    /// The MRO is the hierarchy's, built over owner-resolved superclass and
    /// mixin names, so a bare `superclass A` written in `::B` is `::A`
    /// here.  Comparing the *written* names against the qualified class keys
    /// is what once made every class with a superclass look unknowable
    /// (#2603).
    ///
    /// Shared by [`Self::w308_for_object_var`] and
    /// [`Self::validate_method_on_class`] so the two escape hatches cannot
    /// drift.
    ///
    /// [`ClassDef::inheritance_unknown`]: super::types::ClassDef::inheritance_unknown
    /// [`ClassDef::member_set_incomplete`]: super::types::ClassDef::member_set_incomplete
    pub(super) fn method_set_unknowable(
        &self,
        class_q: &str,
        hierarchy: Option<&super::class_hierarchy::ClassHierarchy>,
        reach: tcl_registry::definer::MethodReach,
    ) -> bool {
        let Some(mro) = hierarchy.and_then(|h| h.mro_map.get(class_q)) else {
            return true;
        };
        mro.iter()
            .any(|ancestor| match self.result.all_classes.get(ancestor) {
                Some(cd) => {
                    cd.inheritance_unknown || cd.member_set_incomplete || !cd.filters.is_empty()
                }
                // The registry lists the exported methods of its classes, not
                // the others `my` reaches.
                None => {
                    !is_oo_base(ancestor)
                        && (reach == tcl_registry::definer::MethodReach::SelfDispatch
                            || self.registry_class_methods(ancestor).is_none())
                }
            })
    }

    /// Whether a definition of a class or object that is not known by name may
    /// give an object of one of `classes` the method `method`. `oo::define
    /// $cls …` may define any class, and `oo::objdefine [self] …` in a method
    /// defines an object of the method's class.
    pub(super) fn unread_definition_may_add(
        &self,
        classes: impl IntoIterator<Item = impl AsRef<str>>,
        method: &str,
        hierarchy: &super::class_hierarchy::ClassHierarchy,
    ) -> bool {
        let any_class = self.result.all_classes.iter().any(|(name, class)| {
            crate::naming::key_tail(name).starts_with(super::state::DYNAMIC_CLASS_MARKER)
                && (class.member_set_incomplete
                    || class.inheritance_unknown
                    || !class.superclasses.is_empty()
                    || !class.mixins.is_empty()
                    || class.methods.contains_key(method)
                    || class.class_methods.contains_key(method))
        });
        let mut makes_classes = false;
        let defines_own_objects = classes.into_iter().any(|class| {
            makes_classes |= self.instances_are_classes(class.as_ref(), Some(hierarchy));
            hierarchy
                .mro_or_self(class.as_ref())
                .iter()
                .any(|ancestor| self.gives_own_objects(ancestor, method, hierarchy))
        });
        any_class || defines_own_objects || self.object_definition_adds(method, makes_classes)
    }

    /// Whether a definition that this document computes may give `class` the
    /// method or property `member`: `oo::define $c …`, a computed member word,
    /// or an alias of the definer.
    pub(in crate::analyser) fn unread_code_may_define_member(
        &self,
        class: &str,
        member: &str,
    ) -> bool {
        let unread = |name: &str, def: &super::types::ClassDef| {
            def.member_set_incomplete
                || crate::naming::key_tail(name).starts_with(super::state::DYNAMIC_CLASS_MARKER)
                    && (def.inheritance_unknown
                        || def.methods.contains_key(member)
                        || def.class_methods.contains_key(member)
                        || def
                            .properties
                            .keys()
                            .any(|name| name == member || crate::naming::is_dynamic_word(name)))
        };
        let is_open = |name: &str| {
            name == class
                || crate::naming::key_tail(name).starts_with(super::state::DYNAMIC_CLASS_MARKER)
        };
        self.result
            .all_classes
            .iter()
            .any(|(name, def)| is_open(name) && unread(name, def))
            || self
                .result
                .command_aliases
                .values()
                .any(|alias| self.definition_grammar(&alias.target).is_some())
    }

    /// Whether a file is loaded between the creation of `class` and `offset`:
    /// its code may define the class too.
    pub(in crate::analyser) fn loads_a_file_before(&self, class: &str, offset: u32) -> bool {
        let Some((registry, class)) = self
            .registry
            .as_deref()
            .zip(self.result.all_classes.get(class))
        else {
            return false;
        };
        let between = class.name_span.end()..offset;
        self.result.command_invocations.iter().any(|call| {
            between.contains(&call.range.start())
                && registry.get(&call.name).is_some_and(|spec| {
                    spec.traits
                        .contains(tcl_registry::Traits::LOADS_EXTERNAL_UNIT)
                })
        })
    }

    /// Whether some `oo::objdefine` may add `method` to an object that this
    /// document also reaches by another variable: any block that names the
    /// method, or an unreadable one in a procedure. `oo::objdefine C …` of a
    /// class changes the class's own command and none of its objects, so it
    /// counts only where the object itself is a class.
    fn object_definition_adds(&self, method: &str, object_is_a_class: bool) -> bool {
        let states = &self.result.object_member_state;
        let of_a_class = |receiver: &String, state: &ObjectMemberState| {
            !object_is_a_class && self.defines_a_class_object(receiver, state)
        };
        let declares = self
            .result
            .object_methods
            .iter()
            .any(|(receiver, methods)| {
                methods.iter().any(|declared| {
                    let mut states = states.get(receiver).into_iter().flatten();
                    declared.def.name == method
                        && !states.any(|state| {
                            state.block_offsets.contains(&declared.objdefine_offset)
                                && of_a_class(receiver, state)
                        })
                })
            });
        declares
            || states
                .iter()
                .flat_map(|(receiver, states)| states.iter().map(move |state| (receiver, state)))
                .any(|(receiver, state)| {
                    (state.methods.contains_key(method) || state.exports.contains(method))
                        && !of_a_class(receiver, state)
                        || state.members_unread
                            && !crate::naming::is_dynamic_word(receiver)
                            && self.result.all_procs.values().any(|proc| {
                                proc.body_span.start() <= state.anchor_offset
                                    && state.anchor_offset <= proc.body_span.end()
                            })
                })
    }

    /// Whether every block of `state` is an `oo::objdefine C …` that names a
    /// class of this document and runs, if at all, as the file loads.
    fn defines_a_class_object(&self, receiver: &str, state: &ObjectMemberState) -> bool {
        let bare = receiver.rsplit("::").next().unwrap_or(receiver);
        let names_an_object = self.result.instance_classes.contains_key(bare)
            || self.result.created_instance_commands.contains(bare);
        !names_an_object
            && state.block_offsets.iter().all(|&offset| {
                let is_written = self
                    .source
                    .get(offset as usize..)
                    .is_some_and(|text| text.starts_with(receiver));
                let namespace = crate::analyser::scope::command_resolution_namespace_at(
                    &self.result.global_scope,
                    offset,
                );
                let named = if receiver.starts_with("::") {
                    receiver.to_owned()
                } else {
                    format!("{}::{receiver}", namespace.trim_end_matches("::"))
                };
                let class = self.class_moved_to(&named).unwrap_or(&named);
                is_written
                    && (class != named || !self.command_name_disturbed(receiver))
                    && !self.result.offset_is_inside_any_definition_body(offset)
                    && (class != named || self.class_live_for_call(class, offset))
            })
    }

    /// The class of this document that its only `rename` moved to `name`.
    fn class_moved_to(&self, name: &str) -> Option<&str> {
        let result = &self.result;
        let (old, _) = result
            .all_classes
            .get_key_value(self.renamed_commands.get(name)?)?;
        let is_only_move = self.renamed_commands.len() == 1
            && self.deleted_commands.keys().eq([old])
            && self.command_aliases.is_empty()
            && !result.all_classes.contains_key(name)
            && !result.all_procs.contains_key(name)
            && !result.all_procs.contains_key(old)
            && (self.command_establishments.get(old)).is_none_or(|made| made.len() == 1);
        is_only_move.then_some(old.as_str())
    }

    /// Whether some `oo::objdefine` declares `method`. A later one may delete it
    /// again, which an object's final state no longer shows.
    fn object_definition_declares(&self, method: &str) -> bool {
        self.result
            .object_methods
            .values()
            .flatten()
            .any(|declared| declared.def.name == method)
    }

    /// Whether a method of `class` runs an `oo::objdefine [self] …` whose
    /// unread members may answer `method`. A mixin whose methods are all known
    /// and are others does not.
    fn gives_own_objects(
        &self,
        class: &str,
        method: &str,
        hierarchy: &super::class_hierarchy::ClassHierarchy,
    ) -> bool {
        let fallback = self
            .class_definer_grammar(class)
            .and_then(|grammar| grammar.unknown_dispatch_method);
        let words: Vec<&str> = std::iter::once(method).chain(fallback).collect();
        let mixin_answers = |name: &String| {
            let mixin = format!("::{}", name.trim_start_matches("::"));
            (hierarchy.mro_or_self(&mixin).iter())
                .any(|class| self.unread_states_in(class).next().is_some())
                || hierarchy.is_property_accessor(self.registry.as_deref(), &mixin, method)
        };
        self.unread_states_in(class).any(|state| {
            !self.result.known_mixins_lack(state, "", &words)
                || state.mixins.iter().any(mixin_answers)
        })
    }

    /// The unread `oo::objdefine` states of computed objects, such as `[self]`
    /// or a variable that may hold it, in the methods of `class`.
    fn unread_states_in<'a>(
        &'a self,
        class: &'a str,
    ) -> impl Iterator<Item = &'a ObjectMemberState> + 'a {
        self.result
            .object_member_state
            .iter()
            .flat_map(|(receiver, states)| states.iter().map(move |state| (receiver, state)))
            .filter(|(receiver, state)| {
                crate::naming::is_dynamic_word(receiver)
                    || (self.source.as_bytes()).get(state.anchor_offset as usize) == Some(&b'$')
            })
            .map(|(_, state)| state)
            .filter(|state| state.members_unread)
            .filter(move |state| {
                self.result.class_body_spans.iter().any(|(owner, body)| {
                    owner == class
                        && body.start() <= state.anchor_offset
                        && state.anchor_offset <= body.end()
                })
            })
    }

    /// Whether an `oo::objdefine` of one of the document's objects may answer
    /// `method`: by its name, an `unknown` handler or an unreadable block.
    fn redefined_object_may_answer(&self, method: &str) -> bool {
        let unknown = self
            .definition_grammar("oo::objdefine")
            .and_then(|grammar| grammar.unknown_dispatch_method);
        self.result
            .object_member_state
            .values()
            .flatten()
            .any(|state| {
                state.members_unread
                    || self.object_definition_declares(method)
                    || state.methods.contains_key(method)
                    || state.exports.contains(method)
                    || unknown.is_some_and(|name| state.methods.contains_key(name))
            })
    }

    /// Suppress W123 diagnostics whose command-name contains a
    /// `$` interpolation that resolves cleanly via SCCP.
    ///
    /// Walks every emitted W123, extracts the command name
    /// from the message, and runs
    /// [`crate::text::fold_interpolation_set`] over the
    /// aggregated SCCP results.  When every resolved value is
    /// a known command, proc, class, or class-tail name, the
    /// W123 is removed.
    ///
    /// **Simplification.**  This uses the union of
    /// every function's SCCP — slightly more permissive
    /// (over-suppresses if a same-named variable in a
    /// different function happens to resolve cleanly) but
    /// safe in practice.  Range-based per-function lookup
    /// could be added later.
    pub(super) fn resolve_interpolated_w123_diagnostics(
        &mut self,
        cu: &crate::compilation_unit::CompilationUnit,
    ) {
        use crate::analyses::{ConstValue, LatticeValue};
        use std::collections::HashMap;

        // Bail early when no W123 carries a ``$`` — the common
        // case for non-iRules code.
        let has_interpolated = self
            .result
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::W123 && d.message.contains('$'));
        if !has_interpolated {
            return;
        }

        // Aggregate SCCP-resolved string sets per variable name
        // across every function in the CU.  Same shape as
        // ``emit_var_command_diagnostics``.
        let mut all_constsets: HashMap<String, HashSet<String>> = HashMap::new();
        let collect_from = |fu: &crate::compilation_unit::FunctionUnit,
                            out: &mut HashMap<String, HashSet<String>>| {
            for ((sym, _ver), lv) in &fu.sccp.values {
                let values: Option<Vec<String>> = match lv {
                    LatticeValue::Const(ConstValue::String(s)) => Some(vec![s.clone()]),
                    LatticeValue::ConstSet(set) => set
                        .iter()
                        .map(|cv| match cv {
                            ConstValue::String(s) => Some(s.clone()),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>(),
                    _ => None,
                };
                let Some(values) = values else { continue };
                let entry = out.entry(fu.ssa.var_name(*sym).to_owned()).or_default();
                for v in values {
                    entry.insert(v);
                }
            }
        };
        collect_from(&cu.top_level, &mut all_constsets);
        for fu in cu.procedures.values() {
            collect_from(fu, &mut all_constsets);
        }

        // Build the universe of names that count as "known
        // commands" for the resolution check.  The same set the emitter uses
        // to skip suggestions.
        let registry = tcl_registry::CommandRegistry::build_default();
        let known_cmds: HashSet<String> = registry.command_names().map(str::to_string).collect();
        // Grouped by tail (unfiltered by deletion — the per-diagnostic live
        // check below does that): a tail may match several qualified
        // procs, each tracked with its own establishing offset so a
        // renamed-or-deleted-away one (with no later re-establishment)
        // doesn't count as resolving this interpolated head — the same
        // question `unresolved.rs`'s `proc_defs_by_tail` already answers for
        // ordinary bareword W123, reused here via
        // `fact_live_for_call` rather than reimplemented).
        let mut proc_defs_by_tail: HashMap<String, Vec<(String, u32)>> = HashMap::new();
        for (qn, def) in &self.result.all_procs {
            if let Some((_, tail)) = qn.rsplit_once("::")
                && !tail.is_empty()
            {
                proc_defs_by_tail
                    .entry(tail.to_string())
                    .or_default()
                    .push((qn.clone(), def.name_span.start()));
            }
        }

        // Walk W123 diagnostics and remove those whose
        // interpolated command name resolves cleanly.
        let drained = std::mem::take(&mut self.result.diagnostics);
        let mut kept: Vec<super::types::Diagnostic> = Vec::with_capacity(drained.len());
        for d in drained {
            if d.code != DiagCode::W123 {
                kept.push(d);
                continue;
            }
            let Some(cmd_name) = d
                .subject
                .as_ref()
                .map(super::types::DiagnosticSubject::name)
            else {
                kept.push(d);
                continue;
            };
            if !cmd_name.contains('$') {
                kept.push(d);
                continue;
            }
            let Some(resolved) =
                crate::text::fold_interpolation_set(cmd_name, &all_constsets, self.lexer_config())
            else {
                kept.push(d);
                continue;
            };
            // All resolved candidates must be known commands — live ones,
            // not a proc renamed or deleted away with no later
            // re-establishment: deleting an already-correct W123 for e.g.
            // `do${suffix}` folding to `doThing` after `rename doThing {}`
            // would be wrong — confirmed against tclsh 8.6.14 that the call
            // still fails "invalid command
            // name").
            let call_off = d.span.start();
            let proc_tail_live = |name: &str| {
                proc_defs_by_tail.get(name).is_some_and(|defs| {
                    defs.iter()
                        .any(|(qn, off)| self.fact_may_be_live_for_call(qn, *off, call_off))
                })
            };
            let proc_qualified_live = |qualified: &str| {
                self.result.all_procs.get(qualified).is_some_and(|p| {
                    self.fact_may_be_live_for_call(qualified, p.name_span.start(), call_off)
                })
            };
            let all_known = resolved.iter().all(|name| {
                known_cmds.contains(name)
                    || proc_tail_live(name)
                    || proc_qualified_live(&format!("::{name}"))
                    || proc_qualified_live(name)
            });
            if all_known {
                // Suppress this W123 — the interpolated head
                // statically resolves to a known command set.
                continue;
            }
            kept.push(d);
        }
        self.result.diagnostics = kept;
    }
}

/// Parse a namespaced-ensemble dispatch head `${prefix}::tail` from the source
/// slice at `span`, returning `(prefix_var_name, tail)`.  Returns `None` when
/// the head isn't this shape.
///
/// Only the **braced** form composes a command path.  A bare `$prefix::tail`
/// is lexed by Tcl as a *single* variable named `prefix::tail` (the runtime
/// reads that variable — it is not `$prefix` followed by a literal `::tail`),
/// so it must NOT be treated as ensemble dispatch.  This only matters after
/// a `${…}` closing brace — the bare VAR token already swallows the `::tail`,
/// so the character after it is never `::`.
fn parse_namespaced_ensemble(
    source: &str,
    span: tcl_lexer::Span,
    config: tcl_lexer::LexerConfig,
) -> Option<(String, String)> {
    let start = span.start() as usize;
    let end = (span.end() as usize).min(source.len());
    if start >= end {
        return None;
    }
    let head = &source[start..end];
    // The reference comes from the shared owner under this document's
    // grammar. A first-`}` scan split `${a{b}c}::tail` at the wrong brace, so
    // the prefix this reports is a variable the source never names.
    let extent = tcl_lexer::var_ref_extent(head.as_bytes(), 0, config)
        .filter(|extent| extent.braced && extent.is_complete())?;
    let (prefix, after) = (extent.name_in(head), &head[extent.end..]);
    let tail = after.strip_prefix("::")?;
    // Both prefix and tail must be non-empty; a `${arr(key)}` array element is
    // not an ensemble prefix.
    if prefix.is_empty() || tail.is_empty() || prefix.contains('(') {
        return None;
    }
    Some((prefix.to_string(), tail.to_string()))
}

/// Harvest `array set arr {k1 v1 k2 v2 …}` literal element values into the
/// constset map keyed by `arr(key)`, so the W307 callback-array suppression
/// can check the *actual* value of `$arr(-command)` against the known-command
/// set.  Without this, the dash-prefixed / callback-suffixed array-key
/// heuristic fires even when SCCP-equivalent literal evidence proves the value
/// is (or isn't) a command.
/// True when `var_name` is an array element `base(key)` whose key denotes a
/// switch-style callback / option registration slot: a dash-prefixed option
/// key (`-command`) or a callback-shaped suffix word
/// (`cmd`/`command`/`callback`/`handler`/`hook`/`proc`). Dispatching such a
/// slot is a designed callback invocation, not a stray non-literal command
/// (FP-OBJ-10); the caller still fires W307 when SCCP proves the slot holds a
/// concrete non-command value.
fn is_callback_array_slot(var_name: &str) -> bool {
    let Some((_base, rest)) = var_name.split_once('(') else {
        return false;
    };
    let Some(key) = rest.strip_suffix(')') else {
        return false;
    };
    if key.starts_with('-') {
        return true;
    }
    let k = key.to_ascii_lowercase();
    ["cmd", "command", "callback", "handler", "hook", "proc"]
        .iter()
        .any(|suffix| k.ends_with(suffix))
}

/// Harvest `(table-base, literal value, value span)` triples
/// from the dispatch-table constructors whose value text is recoverable in
/// the source — `set arr(k) value` / `array set arr {k v …}` /
/// `dict create` / `dict set`.  The span locates the value's own literal
/// token (searched inside the statement's source slice), so a reference
/// anchored there carries the written command name.  Values only reachable
/// through folding (`string map`, computed keys) have no span and are not
/// harvested — the documented abstention.
fn harvest_table_command_value_spans(
    cu: &crate::compilation_unit::CompilationUnit,
    source: &str,
) -> Vec<(String, String, tcl_lexer::Span)> {
    use crate::ir::Statement;
    use tcl_lexer::Span;
    let is_literal = |s: &str| !s.contains('$') && !s.contains('[') && !s.is_empty();
    let base_of = |name: &str| name.split('(').next().unwrap_or(name).to_owned();
    // Locate `needle` inside the statement's source slice, preferring the
    // *last* occurrence (the value word follows the key/name words).
    let locate = |span: Span, needle: &str| -> Option<Span> {
        let slice = source.get(span.start() as usize..span.end() as usize)?;
        let rel = slice.rfind(needle)?;
        let start = span.start() + u32::try_from(rel).ok()?;
        Some(Span::new(start, start + u32::try_from(needle.len()).ok()?))
    };
    // Per-element positions inside a literal list word: walk whitespace-split
    // elements with a running offset (the `list_word_elements` convention).
    let list_elem_spans = |list_text: &str, list_start: u32| -> Vec<(String, Span)> {
        let mut out = Vec::new();
        let mut search = 0usize;
        for elem in list_text.split_whitespace() {
            if let Some(rel) = list_text[search..].find(elem) {
                let idx = search + rel;
                let start = list_start + u32::try_from(idx).unwrap_or(0);
                out.push((
                    elem.to_owned(),
                    Span::new(start, start + u32::try_from(elem.len()).unwrap_or(0)),
                ));
                search = idx + elem.len();
            }
        }
        out
    };
    let mut out = Vec::new();
    let units = std::iter::once(&cu.top_level).chain(cu.procedures.values());
    for fu in units {
        for block in fu.cfg.blocks.values() {
            for stmt in &block.statements {
                let (Statement::Call {
                    span,
                    command,
                    args,
                    ..
                }
                | Statement::Barrier {
                    span,
                    command,
                    args,
                    ..
                }) = stmt
                else {
                    continue;
                };
                let canonical = stmt.canonical_command_or_source();
                match (command.as_str(), canonical) {
                    // set arr(k) value
                    // value-transfer-ok: dataflow — needs each value's token span, which no outcome carries
                    ("set", _) | (_, "::set")
                        if args.len() == 2 && args[0].contains('(') && is_literal(&args[1]) =>
                    {
                        if let Some(vspan) = locate(*span, &args[1]) {
                            out.push((base_of(&args[0]), args[1].clone(), vspan));
                        }
                    }
                    // array set arr {k v ...}
                    // value-transfer-ok: dataflow — needs each value's token span, which no outcome carries
                    ("array", _) | (_, "::array")
                        if args.len() >= 3
                            && args.first().map(String::as_str) == Some("set")
                            && is_literal(&args[2]) =>
                    {
                        let slice_start = span.start() as usize;
                        let Some(slice) = source.get(slice_start..span.end() as usize) else {
                            continue;
                        };
                        let Some(rel) = slice.rfind(args[2].as_str()) else {
                            continue;
                        };
                        let list_start = span.start() + u32::try_from(rel).unwrap_or(0);
                        for (idx, (elem, espan)) in list_elem_spans(&args[2], list_start)
                            .into_iter()
                            .enumerate()
                        {
                            if idx % 2 == 1 {
                                out.push((base_of(&args[1]), elem, espan));
                            }
                        }
                    }
                    // dict set d k value  /  dict create k v ... (assigned via set)
                    // value-transfer-ok: dataflow — needs each value's token span, which no outcome carries
                    ("dict", _) | (_, "::dict")
                        if args.len() >= 4
                            && args.first().map(String::as_str) == Some("set")
                            && is_literal(args.last().expect("len checked")) =>
                    {
                        let value = args.last().expect("len checked");
                        if let Some(vspan) = locate(*span, value) {
                            out.push((base_of(&args[1]), value.clone(), vspan));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

/// Harvest the element writes each statement states itself into the
/// constset map keyed by `arr(key)`: a literal `set arr(k) v` (the lowering's
/// `AssignConst` / `AssignValue` to an element name), and each element a
/// call's registry route writes over its literal words (`array set arr {k v
/// …}`, [`crate::value_transfer::literal_element_writes`]). The lattice
/// holds these in a function without a barrier and loses them in one with
/// a barrier, which widens every value the function holds; the W307
/// callback-array suppression reads the statement's own write either way
/// (FP-OBJ-10 SCCP-evidence override).
fn harvest_element_writes(
    cu: &crate::compilation_unit::CompilationUnit,
    out: &mut HashMap<String, HashSet<String>>,
    registry: &tcl_registry::CommandRegistry,
) {
    use crate::ir::Statement;
    let is_literal = |s: &str| !s.contains('$') && !s.contains('[');
    // `TclObjLookupVarEx`'s element rule, from the one owner.
    let is_element = |name: &str| tcl_syntax::naming::split_element_ref(name).is_some();
    let units = std::iter::once(&cu.top_level).chain(cu.procedures.values());
    for fu in units {
        for block in fu.cfg.blocks.values() {
            for stmt in &block.statements {
                match stmt {
                    Statement::AssignConst { name, value, .. } if is_element(name) => {
                        out.entry(name.clone()).or_default().insert(value.clone());
                    }
                    Statement::AssignValue { name, value, .. }
                        if is_element(name) && is_literal(value) =>
                    {
                        out.entry(name.clone()).or_default().insert(value.clone());
                    }
                    Statement::Call { command, args, .. }
                    | Statement::Barrier { command, args, .. } => {
                        for (array, key, value) in
                            crate::value_transfer::literal_element_writes(registry, command, args)
                        {
                            out.entry(format!("{array}({key})"))
                                .or_default()
                                .insert(value);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Harvest the bindings a dictionary body makes on entry — `dict with d {…}`
/// over a dictionary the lattice knows at the statement: each key the
/// registry's plan binds is a local of the body holding its value, so a `$cmd
/// hi` dispatch inside the body checks `cmd`'s value against the
/// known-command set. The dictionary is read at the version the statement
/// uses, a parameter's interprocedural literal among them.
fn harvest_dict_with_constants(
    cu: &crate::compilation_unit::CompilationUnit,
    out: &mut HashMap<String, HashSet<String>>,
    registry: &tcl_registry::CommandRegistry,
) {
    use crate::ir::Statement;
    use crate::value_transfer::{DictBinder, dict_body, dict_body_operand};
    let units = std::iter::once(&cu.top_level).chain(cu.procedures.values());
    for fu in units {
        for (block_id, block) in &fu.cfg.blocks {
            let Some(ssa_block) = fu.ssa.blocks.get(block_id) else {
                continue;
            };
            for (index, stmt) in block.statements.iter().enumerate() {
                let (Statement::Barrier { command, args, .. }
                | Statement::Call { command, args, .. }) = stmt
                else {
                    continue;
                };
                let Some(dict) = dict_body_operand(registry, command, args) else {
                    continue;
                };
                let dictionary = args.get(dict).and_then(|word| {
                    let symbol = fu.ssa.var_symbol(crate::naming::normalise_var_name(word))?;
                    let version = *ssa_block.statements.get(index)?.uses.get(&symbol)?;
                    match fu.sccp.values.get(&(symbol, version))? {
                        crate::analyses::LatticeValue::Const(value) => {
                            crate::value_transfer::const_text(value)
                        }
                        _ => None,
                    }
                });
                let Some(binders) = dictionary
                    .as_deref()
                    .and_then(|dictionary| dict_body(registry, command, args, dictionary))
                else {
                    continue;
                };
                for binder in binders {
                    if let DictBinder::Key { name, value } = binder {
                        out.entry(name).or_default().insert(value);
                    }
                }
            }
        }
    }
}

/// Sentinel scope key for the W307 dispatcher-suppression maps covering
/// statements outside any proc body; see [`crate::cfg::TOP_LEVEL_KEY`].
const W307_TOP_SCOPE: &str = crate::cfg::TOP_LEVEL_KEY;

/// The variable named by a single `$var` / `${var}` substitution, or `None`.
///
/// The text must be exactly one bare or braced scalar reference whose name
/// is made of word / namespace characters.  Anything else (literals, command
/// subs, composite words, array elements) yields `None`.
fn extract_dollar_var(value: &str, config: tcl_lexer::LexerConfig) -> Option<String> {
    let v = value.trim();
    let extent = tcl_lexer::whole_var_ref(v, config).filter(|e| e.index.is_none())?;
    let name = extent.name_in(v);
    (!name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b':'))
    .then(|| name.to_string())
}

/// The variable returned by a proc's **last** `return $var`, or `None`.
///
/// Walks every block's statements and terminator (returns can lower to either
/// a `Statement::Return` or a `Terminator::Return`) and keeps the last whose
/// value is a single `$var`.  Used by the object-returning-proc inference:
/// a proc returning `$X` where `X` was assigned from a factory is itself an
/// object factory.
/// Per-scope tainted variable names ([`W307_TOP_SCOPE`] for the top level): any
/// tainted SSA version of a name disqualifies it from W307 dispatcher
/// suppression.
fn build_tainted_by_scope(
    cu: &crate::compilation_unit::CompilationUnit,
) -> FxHashMap<String, HashSet<String>> {
    let tainted_names_of = |fu: &crate::compilation_unit::FunctionUnit| -> HashSet<String> {
        fu.taints
            .iter()
            .filter(|(_, tl)| tl.is_tainted())
            .map(|((sym, _ver), _)| fu.ssa.var_name(*sym).to_owned())
            .collect()
    };
    let mut tainted_by_scope: FxHashMap<String, HashSet<String>> = FxHashMap::default();
    let top_tainted = tainted_names_of(&cu.top_level);
    if !top_tainted.is_empty() {
        tainted_by_scope.insert(W307_TOP_SCOPE.to_owned(), top_tainted);
    }
    for (qname, fu) in &cu.procedures {
        let names = tainted_names_of(fu);
        if !names.is_empty() {
            tainted_by_scope.insert(qname.clone(), names);
        }
    }
    tainted_by_scope
}

/// Aggregate constant-string knowledge (var name → flat CONST/CONSTSET value
/// set) across the top level, every proc, and every method body of `cu`,
/// then fold in the element writes each statement states and the keys a
/// `dict with` binds.  Used by the W307 non-literal-command-name check.
fn aggregate_constsets(
    cu: &crate::compilation_unit::CompilationUnit,
    registry: Option<&tcl_registry::CommandRegistry>,
) -> std::collections::HashMap<String, HashSet<String>> {
    let mut all_constsets: std::collections::HashMap<String, HashSet<String>> =
        std::collections::HashMap::new();
    let collect_from =
        |fu: &crate::compilation_unit::FunctionUnit,
         out: &mut std::collections::HashMap<String, HashSet<String>>| {
            for ((sym, _ver), lv) in &fu.sccp.values {
                let Some(values) = lattice_command_values(lv) else {
                    continue;
                };
                let entry = out.entry(fu.ssa.var_name(*sym).to_owned()).or_default();
                for v in values {
                    entry.insert(v);
                }
            }
        };
    collect_from(&cu.top_level, &mut all_constsets);
    for fu in cu.procedures.values() {
        collect_from(fu, &mut all_constsets);
    }
    // A literal `set cmd nope` inside an `oo::class` method body must be
    // captured so SCCP can prove `$cmd` is a non-command — defeating the
    // blanket `in_method` W307 suppression.
    for fu in cu.methods.values() {
        collect_from(fu, &mut all_constsets);
    }

    if let Some(registry) = registry {
        harvest_element_writes(cu, &mut all_constsets, registry);
        harvest_dict_with_constants(cu, &mut all_constsets, registry);
    }
    all_constsets
}

/// The per-proc maps built by the factory-object analysis in
/// [`Analyser::compute_factory_object_ranges`]: factory-local vars, the
/// `{var -> rhs command head}` assignment map, the last returned var, and the
/// set of procs proven object-returning.
#[derive(Default)]
struct FactoryMaps {
    factory_locals: FxHashMap<String, HashSet<String>>,
    assigns: FxHashMap<String, FxHashMap<String, String>>,
    return_var: FxHashMap<String, Option<String>>,
    object_returning: FxHashSet<String>,
}

/// Populate [`FactoryMaps`] for one analysable unit (`qname` / `fu`): record
/// every `set X [head …]` assignment, mark `X` a factory local when `head` is
/// object-returning and not a user proc, capture the last returned var, and
/// seed `object_returning` when *every* return value is an object-returning
/// command substitution.
fn seed_factory_maps(
    qname: &str,
    fu: &crate::compilation_unit::FunctionUnit,
    is_object_returning_head: &impl Fn(&str) -> bool,
    is_user_proc: &impl Fn(&str) -> bool,
    maps: &mut FactoryMaps,
    config: tcl_lexer::LexerConfig,
) {
    use crate::ir::Statement;
    let mut names = HashSet::new();
    let mut amap = FxHashMap::default();
    for block in fu.cfg.blocks.values() {
        for stmt in &block.statements {
            let Statement::AssignValue { name, value, .. } = stmt else {
                continue;
            };
            let Some((head, _)) =
                crate::value_shapes::parse_command_substitution_with_config(value.trim(), config)
            else {
                continue;
            };
            amap.insert(name.clone(), head.clone());
            if is_object_returning_head(&head) && !is_user_proc(&head) {
                names.insert(name.clone());
            }
        }
    }
    maps.factory_locals.insert(qname.to_string(), names);
    maps.assigns.insert(qname.to_string(), amap);
    maps.return_var
        .insert(qname.to_string(), last_return_var_of(&fu.cfg, config));
    // Seed: a proc whose every return value is a namespaced object-returning
    // cmd-sub is itself object-returning (G4: ALL returns must qualify, so a
    // string-returning branch disqualifies).
    let rvs = return_values_of(&fu.cfg);
    if !rvs.is_empty()
        && rvs.iter().all(|rv| {
            crate::value_shapes::parse_command_substitution_with_config(rv.trim(), config)
                .is_some_and(|(head, _)| is_object_returning_head(&head))
        })
    {
        maps.object_returning.insert(qname.to_string());
    }
}

/// Fixpoint over the factory-object analysis maps for
/// [`Analyser::compute_factory_object_ranges`].
///
/// First propagates `object_returning`: a proc whose returned var is assigned
/// `[other]` where `other` is a proven object-returning user proc is itself
/// object-returning — iterated to a fixpoint.  Then extends `factory_locals`:
/// a `set X [user_proc]` whose proc is now proven object-returning makes `X` a
/// factory local too.  `bare_to_qnames` resolves relative call heads to the
/// qualified names the analysis is keyed on.
fn propagate_object_returning(
    return_var: &FxHashMap<String, Option<String>>,
    assigns: &FxHashMap<String, FxHashMap<String, String>>,
    bare_to_qnames: &FxHashMap<&str, Vec<&str>>,
    object_returning: &mut FxHashSet<String>,
    factory_locals: &mut FxHashMap<String, HashSet<String>>,
) {
    let resolve_candidates = |head: &str| -> Vec<String> {
        let mut c = vec![head.to_string(), format!("::{head}")];
        if let Some(qs) = bare_to_qnames.get(head) {
            c.extend(qs.iter().map(|s| (*s).to_string()));
        }
        c
    };

    // Fixpoint: a proc whose returned var is assigned `[other]` where
    // `other` is a proven object-returning user proc is itself one.
    let mut changed = true;
    while changed {
        changed = false;
        for (qname, rv) in return_var {
            let Some(rv) = rv else { continue };
            if object_returning.contains(qname) {
                continue;
            }
            let Some(rhs) = assigns.get(qname).and_then(|m| m.get(rv)) else {
                continue;
            };
            if resolve_candidates(rhs)
                .iter()
                .any(|c| object_returning.contains(c))
            {
                object_returning.insert(qname.clone());
                changed = true;
            }
        }
    }
    // Extend factory locals: `set X [user_proc]` where the proc is now
    // proven object-returning makes `X` a factory local too.
    for (qname, amap) in assigns {
        let mut add = FxHashSet::default();
        for (var, head) in amap {
            if factory_locals.get(qname).is_some_and(|s| s.contains(var)) {
                continue;
            }
            if resolve_candidates(head)
                .iter()
                .any(|c| object_returning.contains(c))
            {
                add.insert(var.clone());
            }
        }
        factory_locals.entry(qname.clone()).or_default().extend(add);
    }
}

fn last_return_var_of(
    cfg: &crate::cfg::Function,
    config: tcl_lexer::LexerConfig,
) -> Option<String> {
    use crate::cfg::Terminator;
    use crate::ir::Statement;
    let mut last = None;
    for block in cfg.blocks.values() {
        for stmt in &block.statements {
            if let Statement::Return { value: Some(v), .. } = stmt
                && let Some(name) = extract_dollar_var(v, config)
            {
                last = Some(name);
            }
        }
        if let Some(Terminator::Return { value: Some(v), .. }) = &block.terminator
            && let Some(name) = extract_dollar_var(v, config)
        {
            last = Some(name);
        }
    }
    last
}

/// Every return value (statement + terminator) a proc body can produce, as raw
/// text.  Seeds the object-returning-proc inference.
fn return_values_of(cfg: &crate::cfg::Function) -> Vec<String> {
    use crate::cfg::Terminator;
    use crate::ir::Statement;
    let mut out = Vec::new();
    for block in cfg.blocks.values() {
        for stmt in &block.statements {
            if let Statement::Return { value: Some(v), .. } = stmt {
                out.push(v.clone());
            }
        }
        if let Some(Terminator::Return { value: Some(v), .. }) = &block.terminator {
            out.push(v.clone());
        }
    }
    out
}

/// External OO base classes that aren't in the per-document
/// ``ClassDef`` index but are recognised as legitimate
/// superclasses / mixins for W308 / W308-related gates.
const OO_BASE: [&str; 2] = ["oo::object", "oo::class"];

/// Whether `name`, as written or `::`-qualified, is one of [`OO_BASE`].
pub(super) fn is_oo_base(name: &str) -> bool {
    OO_BASE.contains(&name.trim_start_matches("::"))
}

/// Expand a CONST / CONSTSET lattice value into the flat set of its
/// string values, or `None` for any non-string-constant lattice state.
fn lattice_command_values(lv: &crate::analyses::LatticeValue) -> Option<Vec<String>> {
    use crate::analyses::{ConstValue, LatticeValue};
    match lv {
        LatticeValue::Const(ConstValue::String(s)) => Some(vec![s.clone()]),
        LatticeValue::ConstSet(set) => set
            .iter()
            .map(|cv| match cv {
                ConstValue::String(s) => Some(s.clone()),
                _ => None,
            })
            .collect::<Option<Vec<_>>>(),
        _ => None,
    }
}

/// The SCCP value set of `var_name` at the SSA use-version that reaches
/// the dispatch statement at `offset` (W307 per-SSA-version refinement).
///
/// The merged `all_constsets` map unions every version of a variable,
/// so `set c notacommand; set c parse; $c x` wrongly keeps
/// `notacommand` in the set even though only the `parse` version
/// reaches the dispatch. Reading the value at the use site's exact
/// version removes that false positive.
///
/// Purely additive: returns a set only when a CFG statement containing
/// `offset` that *uses* `var_name` is found and its version has a
/// concrete CONST / CONSTSET value — otherwise `None`, and the caller
/// falls back to the merged-set logic. Never broadens a fire into a
/// suppression unsoundly — the value is the exact one flowing into the
/// dispatch.
/// Index of the innermost proc body range containing `off`, or `None` for the
/// top-level sentinel scope.  `proc_body_ranges` is sorted largest-start-first,
/// so the reverse scan finds the innermost enclosing range (procs don't nest,
/// but `namespace eval` bodies can wrap several, so this stays robust).
fn w307_enclosing_idx(
    proc_body_ranges: &[(u32, u32, String, HashSet<String>)],
    off: u32,
) -> Option<usize> {
    proc_body_ranges
        .iter()
        .enumerate()
        .rev()
        .find(|(_, (s, e, _, _))| *s <= off && off <= *e)
        .map(|(i, _)| i)
}

fn w307_precise_cmd_values(
    func_ranges: &[(String, u32, u32)],
    fu_by_qname: &std::collections::HashMap<String, &crate::compilation_unit::FunctionUnit>,
    offset: u32,
    var_name: &str,
) -> Option<HashSet<String>> {
    // Narrowest function range containing `offset`.
    let mut best: Option<(u32, &str)> = None;
    for (qname, start, end) in func_ranges {
        if *start <= offset && offset <= *end {
            let width = end - start;
            if best.is_none_or(|(bw, _)| width < bw) {
                best = Some((width, qname.as_str()));
            }
        }
    }
    let fu = fu_by_qname.get(best?.1)?;
    // A command-head variable that is not an SSA variable of `fu` has no
    // precise per-version value here.
    let sym = fu.ssa.var_symbol(var_name)?;

    // Narrowest CFG statement containing `offset` that uses `var_name`,
    // reading its SSA use-version (CFG / SSA blocks are parallel-indexed).
    let mut best_width: Option<u32> = None;
    let mut best_version: Option<u32> = None;
    for (block_name, block) in &fu.cfg.blocks {
        let Some(ssa_block) = fu.ssa.blocks.get(block_name) else {
            continue;
        };
        for (idx, stmt) in block.statements.iter().enumerate() {
            let span = fu.abs_span(stmt.span());
            if !(span.start() <= offset && offset <= span.end()) {
                continue;
            }
            let Some(ssa_stmt) = ssa_block.statements.get(idx) else {
                continue;
            };
            let Some(version) = ssa_stmt.uses.get(&sym) else {
                continue;
            };
            let width = span.end() - span.start();
            if best_width.is_none_or(|bw| width < bw) {
                best_width = Some(width);
                best_version = Some(*version);
            }
        }
    }
    let version = best_version?;
    let lv = fu.sccp.values.get(&(sym, version))?;
    Some(lattice_command_values(lv)?.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::extract_dollar_var;

    /// `${a}x${b}` is two references and `$a:b` is `$a` then text `:b` in
    /// every release (8.4.20–9.1.0), so neither returns one variable.
    #[test]
    fn extract_dollar_var_takes_one_whole_reference() {
        let config = tcl_lexer::LexerConfig::default();
        assert_eq!(extract_dollar_var(" $o ", config).as_deref(), Some("o"));
        assert_eq!(
            extract_dollar_var("${ns::o}", config).as_deref(),
            Some("ns::o")
        );
        assert_eq!(extract_dollar_var("${a}x${b}", config), None);
        assert_eq!(extract_dollar_var("$a:b", config), None);
        assert_eq!(extract_dollar_var("$a(i)", config), None);
    }
}
