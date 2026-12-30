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
//! The instance variables of `TclOO` classes, by name.
//!
//! A class's `variable n` links `n` into every method body the class defines,
//! and `my variable n` links it into one body. Each names the variable `n` of
//! the object's namespace, so a class and those it inherits from share it.

use std::collections::{BTreeMap, BTreeSet};

use tcl_binding::registry_invocation::source_structure::source_registry_words;
use tcl_diagnostics::analyser::class_hierarchy::ClassHierarchy;
use tcl_diagnostics::analyser::{AnalysisResult, Scope, VariableNameOperandKind};
use tcl_ide_model::MAX_SCOPE_WALK_DEPTH;
use tcl_ide_model::executable_regions::visit_analysis_executable_commands;
use tcl_lexer::Span;
use tcl_model::scope::ScopeKind;
use tcl_registry::ArgRole;
use tcl_registry::prelude::Traits;
use tcl_syntax::naming;

use crate::named_variables::variable_operands;
use crate::variable_queries::source_frame_extent;

/// One variable name of the objects of related classes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstanceVariable {
    name: String,
    classes: BTreeSet<String>,
    /// Classes that `classes` inherit from, and classes that inherit from
    /// them, whichever document declares each.
    above: BTreeSet<String>,
    below: BTreeSet<String>,
}

/// A method body of a class.
struct Body<'a> {
    class: &'a str,
    span: Span,
    formals: Vec<&'a str>,
    /// Names the body links to the object's variables, at the linking word.
    linked: BTreeMap<String, Span>,
    /// Names the body links to other variables.
    taken: BTreeSet<String>,
}

/// The class bodies of a document and the variable words in them.
struct Document<'a> {
    analysis: &'a AnalysisResult,
    bodies: Vec<Body<'a>>,
    words: BTreeMap<(u32, u32), String>,
}

impl<'a> Document<'a> {
    fn read(source: &str, analysis: &'a AnalysisResult) -> Self {
        let bodies = method_bodies(analysis);
        let mut words = BTreeMap::new();
        if !bodies.is_empty() {
            let operands = variable_operands(analysis);
            // A method that the analysis never ran keeps no words of its own.
            for operand in &operands {
                let text = source.get(operand.span.as_range()).unwrap_or_default();
                if operand.kind != VariableNameOperandKind::WriteList
                    && !naming::is_dynamic_word(text)
                    && naming::is_bare_var_name(base_name(text))
                {
                    let place = (operand.span.start(), operand.span.end());
                    words.insert(place, base_name(text).to_owned());
                }
            }
            for (span, name) in analysis.written_variable_names(&operands) {
                words.insert((span.start(), span.end()), base_name(&name).to_owned());
            }
        }
        let mut document = Self {
            analysis,
            bodies,
            words,
        };
        document.read_links(source);
        document
    }

    fn read_links(&mut self, source: &str) {
        let Some(input) = self.analysis.resolved_input.as_ref() else {
            return;
        };
        if self.bodies.is_empty() {
            return;
        }
        let context = input.context_registry();
        let mut links = Vec::new();
        visit_analysis_executable_commands(source, self.analysis, &mut |command, _, _| {
            let Some(words) = source_registry_words(source, self.analysis, command) else {
                return false;
            };
            let own = words
                .with_source_schema(&context, |schema| {
                    let traits = schema.semantics.traits;
                    traits.contains(Traits::CREATES_SCOPE_ALIAS).then(|| {
                        // `classvariable` links a variable of the class.
                        !traits.intersects(
                            Traits::ALIASES_GLOBAL | Traits::TCLOO_REQUIRES_METHOD_FRAME,
                        ) && schema.authored_source_scope_alias_arguments().is_some_and(
                            |positions| {
                                positions
                                    .iter()
                                    .all(|position| position.preceding_read.is_none())
                            },
                        )
                    })
                })
                .flatten();
            if let Some(own) = own {
                links.extend(
                    words
                        .written_argument_roles()
                        .into_iter()
                        .filter(|&(_, role)| role == ArgRole::VarWrite)
                        .filter_map(|(index, _)| command.argv.get(index + 1))
                        .map(|word| (word.span, own)),
                );
            }
            false
        });
        for (span, own) in links {
            let Some(name) = self.words.get(&(span.start(), span.end())).cloned() else {
                continue;
            };
            if let Some(index) = self.body_index(span.start()) {
                let body = &mut self.bodies[index];
                if own {
                    body.linked.entry(name).or_insert(span);
                } else {
                    body.taken.insert(name);
                }
            }
        }
    }

    /// The method body whose own frame holds `offset`.
    fn body_index(&self, offset: u32) -> Option<usize> {
        let frame = source_frame_extent(self.analysis, offset)?;
        self.bodies
            .iter()
            .position(|body| (body.span.start(), body.span.end()) == frame)
    }

    fn declares(&self, class: &str, name: &str) -> bool {
        self.analysis
            .all_classes
            .get(class)
            .is_some_and(|class| class.variable_words.iter().any(|(own, _)| own == name))
    }

    fn holds(&self, body: &Body<'_>, name: &str) -> bool {
        !body.formals.contains(&name)
            && !body.taken.contains(name)
            && (body.linked.contains_key(name) || self.declares(body.class, name))
    }

    /// The classes that name the instance variable `name`.
    fn users(&self, name: &str) -> BTreeSet<&'a str> {
        self.analysis
            .all_classes
            .keys()
            .map(String::as_str)
            .filter(|class| self.declares(class, name))
            .chain(
                self.bodies
                    .iter()
                    .filter(|body| self.holds(body, name))
                    .map(|body| body.class),
            )
            .collect()
    }
}

impl InstanceVariable {
    /// The instance variable that the word at `offset` names.
    #[must_use]
    pub fn at(source: &str, analysis: &AnalysisResult, offset: u32) -> Option<Self> {
        let holds = |span: Span| span.start() <= offset && offset <= span.end();
        let declared = analysis.all_classes.iter().find_map(|(class, record)| {
            let (name, _) = record
                .variable_words
                .iter()
                .find(|(_, span)| holds(*span))?;
            Some((class.clone(), name.clone()))
        });
        let (class, name) = declared.or_else(|| {
            let frame = source_frame_extent(analysis, offset)?;
            method_bodies(analysis)
                .iter()
                .any(|body| (body.span.start(), body.span.end()) == frame)
                .then_some(())?;
            let document = Document::read(source, analysis);
            let body = &document.bodies[document.body_index(offset)?];
            let (_, name) = document
                .words
                .iter()
                .filter(|&(&(start, end), _)| holds(Span::new(start, end)))
                // `$k` in `$a($k)` is nearer than `$a`.
                .min_by_key(|&(&(start, end), _)| end - start)?;
            document
                .holds(body, name)
                .then(|| (body.class.to_owned(), name.clone()))
        })?;
        let mut variable = Self {
            name,
            classes: BTreeSet::from([class]),
            above: BTreeSet::new(),
            below: BTreeSet::new(),
        };
        while variable.widen(source, analysis) {}
        Some(variable)
    }

    /// The simple name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The classes whose methods name the variable.
    pub fn classes(&self) -> impl Iterator<Item = &str> {
        self.classes.iter().map(String::as_str)
    }

    /// The same classes' variable `name`.
    #[must_use]
    pub fn renamed(&self, name: &str) -> Self {
        Self {
            name: name.to_owned(),
            ..self.clone()
        }
    }

    /// Adds the classes of a document that share this variable with one
    /// already known, and tells whether it learned anything.
    pub fn widen(&mut self, source: &str, analysis: &AnalysisResult) -> bool {
        let relatives = self.widen_family(analysis);
        let document = Document::read(source, analysis);
        let hierarchy = analysis.class_hierarchy();
        let shared: Vec<_> = document
            .users(&self.name)
            .into_iter()
            .filter(|class| {
                !self.classes.contains(*class)
                    && (self.above.contains(*class)
                        || self.below.contains(*class)
                        || self
                            .classes
                            .iter()
                            .any(|known| related(hierarchy, known, class)))
            })
            .map(str::to_owned)
            .collect();
        let found = !shared.is_empty();
        self.classes.extend(shared);
        found || relatives
    }

    /// Follows the class relations that a document writes. A base class of
    /// another document is known here by its name only.
    fn widen_family(&mut self, analysis: &AnalysisResult) -> bool {
        let known = self.above.len() + self.below.len();
        for (class, record) in &analysis.all_classes {
            let bases = record.superclasses.iter().chain(&record.mixins);
            let bases: Vec<_> = bases
                .flat_map(|written| base_class_names(analysis, class, written))
                .collect();
            if self.classes.contains(class) || self.above.contains(class) {
                self.above.extend(bases.iter().cloned());
            }
            let inherits = |base: &String| self.classes.contains(base) || self.below.contains(base);
            if bases.iter().any(inherits) {
                self.below.insert(class.clone());
            }
        }
        known != self.above.len() + self.below.len()
    }

    /// The method bodies of these classes that the analysis did not enter, so
    /// that their variable words are unknown.
    #[must_use]
    pub fn unread_bodies(&self, analysis: &AnalysisResult) -> Vec<Span> {
        let read = method_bodies(analysis);
        self.classes
            .iter()
            // drift-ok: `classes` holds the qualified keys of `all_classes`
            .filter_map(|class| analysis.all_classes.get(class))
            .flat_map(|class| {
                class
                    .methods
                    .values()
                    .chain(&class.constructors)
                    .chain(&class.destructor)
            })
            .map(|method| method.body_span)
            .filter(|span| !span.is_empty() && !read.iter().any(|body| body.span == *span))
            .collect()
    }

    /// The words of the document that name the variable, in source order.
    #[must_use]
    pub fn words(&self, source: &str, analysis: &AnalysisResult) -> Vec<Span> {
        let document = Document::read(source, analysis);
        let used = document
            .words
            .iter()
            .filter(|&(&(start, _), name)| {
                *name == self.name
                    && document.body_index(start).is_some_and(|index| {
                        let body = &document.bodies[index];
                        self.classes.contains(body.class) && document.holds(body, name)
                    })
            })
            .map(|(&(start, end), _)| Span::new(start, end));
        let mut spans: Vec<_> = self.class_words(analysis).chain(used).collect();
        spans.sort_by_key(|span| (span.start(), span.end()));
        spans.dedup();
        spans
    }

    /// The extents of the document's method bodies whose object can hold the
    /// variable.
    #[must_use]
    pub fn body_extents(&self, analysis: &AnalysisResult) -> Vec<(u32, u32)> {
        method_bodies(analysis)
            .iter()
            .filter(|body| self.classes.contains(body.class))
            .map(|body| (body.span.start(), body.span.end()))
            .collect()
    }

    /// The words that declare the variable: those of the class definitions,
    /// or else those that link it into a method body.
    #[must_use]
    pub fn declarations(&self, source: &str, analysis: &AnalysisResult) -> Vec<Span> {
        let declared: Vec<_> = self.class_words(analysis).collect();
        if !declared.is_empty() {
            return declared;
        }
        Document::read(source, analysis)
            .bodies
            .iter()
            .filter(|body| self.classes.contains(body.class))
            .filter_map(|body| body.linked.get(&self.name).copied())
            .collect()
    }

    fn class_words(&self, analysis: &AnalysisResult) -> impl Iterator<Item = Span> {
        self.classes
            .iter()
            // drift-ok: `classes` holds the qualified keys of `all_classes`
            .filter_map(|class| analysis.all_classes.get(class))
            .flat_map(|class| &class.variable_words)
            .filter(|(name, _)| *name == self.name)
            .map(|&(_, span)| span)
    }
}

/// The class that `written` names in the definition of `class`, or every class
/// it may name where this document declares none of them.
fn base_class_names(analysis: &AnalysisResult, class: &str, written: &str) -> Vec<String> {
    let (namespace, _) = naming::key_holder_and_tail(class);
    let namespace = if namespace.is_empty() {
        "::"
    } else {
        namespace
    };
    let names =
        naming::command_resolution_candidates_from_namespace_keys::<&str>(namespace, &[], written);
    match names
        .iter()
        .find(|name| analysis.all_classes.contains_key(*name))
    {
        Some(declared) => vec![declared.clone()],
        None => names,
    }
}

fn related(hierarchy: &ClassHierarchy, left: &str, right: &str) -> bool {
    hierarchy.is_subtype(left, right) || hierarchy.is_subtype(right, left)
}

fn base_name(name: &str) -> &str {
    naming::split_element_ref(name).map_or(name, |(root, _)| root)
}

fn method_bodies(analysis: &AnalysisResult) -> Vec<Body<'_>> {
    let mut bodies = Vec::new();
    collect_method_bodies(analysis, &analysis.global_scope, 0, &mut bodies);
    bodies
}

fn collect_method_bodies<'a>(
    analysis: &'a AnalysisResult,
    scope: &'a Scope,
    depth: u32,
    out: &mut Vec<Body<'a>>,
) {
    if MAX_SCOPE_WALK_DEPTH.exceeded(depth) {
        return;
    }
    for child in &scope.children {
        // The body that initialises the class runs in the class, not in an object.
        let initialises = child.oo_global_resolution && !child.oo_method_frame;
        if child.kind == ScopeKind::Method
            && !initialises
            && let (Some(class), Some(span)) = (&child.oo_defining_class, child.body_span)
        {
            out.push(Body {
                class,
                span,
                formals: formals(analysis, class, span),
                linked: BTreeMap::new(),
                taken: BTreeSet::new(),
            });
        }
        collect_method_bodies(analysis, child, depth + 1, out);
    }
}

fn formals<'a>(analysis: &'a AnalysisResult, class: &str, body: Span) -> Vec<&'a str> {
    let Some(class) = analysis.all_classes.get(class) else {
        return Vec::new();
    };
    class
        .methods
        .values()
        .chain(&class.constructors)
        .chain(&class.destructor)
        .filter(|method| method.body_span == body)
        .flat_map(|method| &method.params)
        .map(|formal| formal.name.as_str())
        .collect()
}
