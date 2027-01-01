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

//! One instance variable across the classes that share an object.
//!
//! `variable v` in a class and in its superclass, and `my variable v` in a
//! method of either, all name one cell: the variable `v` of the object's
//! namespace (tclsh 8.6.18 / 9.0.4). The analyser ties the methods of one
//! class to that class's own declaration, so references and rename ask here
//! for the rest. A class's own variables (`initialise {variable n}`,
//! `classvariable n`) are a cell of that class alone.

use tcl_compiler::analyser::{AnalysisResult, Scope, VarDef};
use tcl_compiler::segmenter::SegmentedCommand;
use tcl_lexer::{Span, TokenType};
use tcl_registry::definer::{
    DeclaredMemberVisibility, DefinitionBodyGrammar, MemberKind, TclOoDefinitionSide,
};
use tcl_registry::value_transfer::AliasFrame;
use tcl_registry::{ArgRole, Traits};

use crate::member_sites::{Document, contains};

/// Whose variable a word names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holder {
    /// An object of the class.
    Object,
    /// An object of the class, kept apart from other classes by `private`.
    PrivateObject,
    /// The class itself.
    Class,
}

/// A word that names a variable of an object or a class.
pub(crate) struct Word<'a> {
    pub(crate) class_q: &'a str,
    pub(crate) holder: Holder,
    pub(crate) span: Span,
}

/// Every span, apart from the definition of `var_def`, that names the
/// variable `var_def` stands for.
pub(crate) fn reference_spans(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    var_def: &VarDef,
) -> Vec<Span> {
    let mut spans = crate::definition::linked_var_reference_spans(&analysis.global_scope, var_def);
    let cell = cell_words(source, dialect, analysis, var_def);
    let declared: Vec<Span> = cell.iter().map(|word| word.span).collect();
    let classes: Vec<&str> = cell
        .iter()
        .filter(|word| word.holder == Holder::Object)
        .map(|word| word.class_q)
        .collect();
    let of_cell = |variable: &VarDef| {
        declared.contains(&variable.definition_span)
            || variable.name == var_def.name
                && class_of_undeclared(analysis, variable)
                    .is_some_and(|class| classes.contains(&class))
    };
    collect_references(&analysis.global_scope, &of_cell, &mut spans, 0);
    spans.extend(declared);
    spans.retain(|span| *span != var_def.definition_span);
    spans.sort_unstable_by_key(|span| (span.start(), span.end()));
    spans.dedup();
    spans
}

/// Why the instance variable `var_def` cannot take another name: a property
/// without its own reader or writer keeps its value there. Answers the
/// property's declaration.
pub(crate) fn property_kept_in(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    var_def: &VarDef,
) -> Option<Span> {
    let cell = cell_words(source, dialect, analysis, var_def);
    let hierarchy = analysis.class_hierarchy();
    cell.iter()
        .filter(|word| word.holder == Holder::Object)
        .flat_map(|word| hierarchy.mro_or_self(word.class_q))
        .filter_map(|class| {
            analysis
                .all_classes
                .get(&class)?
                .properties
                .get(&var_def.name)
        })
        .find(|property| !(property.has_getter && property.has_setter))
        .map(|property| property.name_span)
}

/// A definition word that Tcl does not have, `accessor v` of a procedure
/// `oo::define::accessor`, may write code that names the instance variable
/// `var_def`. Answers the word that is its name.
pub(crate) fn named_by_a_procedure(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    var_def: &VarDef,
) -> Option<Span> {
    let document = Document::new(source, dialect, analysis);
    let query = Some(dialect.surface_query());
    cell_words(source, dialect, analysis, var_def)
        .iter()
        .filter_map(|word| Some((analysis.all_classes.get(word.class_q)?, word.class_q)))
        .filter_map(|(class, class_q)| Some((class, document.grammar(class_q)?)))
        .flat_map(|(class, grammar)| {
            crate::references::class_definition_statements(source, dialect, analysis, class)
                .into_iter()
                .filter(move |(statement, at)| {
                    statement.texts.get(*at).is_some_and(|word| {
                        grammar
                            .tcloo_definition_member(word, TclOoDefinitionSide::Class, query)
                            .is_none()
                    })
                })
        })
        .find_map(|(statement, at)| {
            (at + 1..statement.argv.len()).find_map(|index| {
                crate::member_sites::literal(&statement, index)
                    .filter(|(text, _)| *text == var_def.name)
                    .map(|(_, token)| token.span)
            })
        })
}

/// The classes whose code names the variable `name` of their objects.
pub(crate) fn classes_naming<'a>(
    document: Document<'a>,
    name: &str,
) -> impl Iterator<Item = &'a str> {
    words_naming(document, name)
        .into_iter()
        .filter(|word| word.holder == Holder::Object)
        .map(|word| word.class_q)
}

/// The classes in whose definition or methods this file declares or links the
/// variable `name` of their objects.
pub(crate) fn classes_declaring<'a>(document: Document<'a>, name: &str) -> Vec<&'a str> {
    classes_naming(document, name).collect()
}

/// Every span that names the variable `name` of the objects of `classes`.
pub(crate) fn places_in(document: Document<'_>, name: &str, classes: &[String]) -> Vec<Span> {
    let mut spans: Vec<Span> = words_naming(document, name)
        .iter()
        .filter(|word| word.holder == Holder::Object)
        .filter(|word| classes.iter().any(|class| class == word.class_q))
        .map(|word| word.span)
        .collect();
    let declared = spans.clone();
    let scope = &document.analysis.global_scope;
    let of_cell = |variable: &VarDef| declared.contains(&variable.definition_span);
    collect_references(scope, &of_cell, &mut spans, 0);
    spans
}

/// The class and the name of the object variable that the cursor names.
pub(crate) fn object_variable_at(
    document: Document<'_>,
    line: u32,
    character: u32,
    offset: u32,
) -> Option<(String, String)> {
    use crate::definition as def;
    let analysis = document.analysis;
    let scope = &analysis.global_scope;
    let class_q = def::enclosing_class_at(analysis, offset)?;
    let written = def::substituting_var_at_position(
        document.source,
        document.dialect,
        line,
        character,
        offset,
    );
    let variable = match &written {
        Some(name) => {
            let fallback = analysis.ns_var_global_fallback();
            def::lookup_var_in_scope_chain(scope, offset, name, fallback)
        }
        None => def::var_def_at_declaration_offset(scope, offset),
    };
    if let Some(variable) = variable
        && let Some(word) = words_naming(document, &variable.name)
            .into_iter()
            .find(|word| word.span == variable.definition_span)
    {
        return (word.holder == Holder::Object)
            .then(|| (word.class_q.to_owned(), variable.name.clone()));
    }
    // The declaration of the class is in another file.
    let name = match written {
        Some(name) => name,
        None => variable?.name.clone(),
    };
    let class = analysis.all_classes.get(class_q)?;
    let is_parameter = class
        .methods
        .values()
        .chain(class.class_methods.values())
        .chain(&class.constructors)
        .filter(|method| contains(method.body_span, offset))
        .any(|method| method.params.iter().any(|param| param.name == name));
    let of_class = document.in_member_body(offset)
        && !is_parameter
        && class.variables.contains(&name)
        && !classes_declaring(document, &name).contains(&class_q);
    of_class.then(|| (class_q.to_owned(), name))
}

/// The class whose method uses `variable`, when an earlier definition of the
/// class declares it: `oo::define C method m {} {…}` in a class with
/// `variable v`. Its definition is then an empty place at the start of the
/// method's body.
fn class_of_undeclared<'a>(analysis: &'a AnalysisResult, variable: &VarDef) -> Option<&'a str> {
    let place = variable.definition_span;
    if !place.is_empty() {
        return None;
    }
    analysis
        .all_classes
        .iter()
        .find(|(_, class)| {
            class.variables.contains(&variable.name)
                && crate::references::method_bodies(class).any(|body| body.start() == place.start())
        })
        .map(|(class_q, _)| class_q.as_str())
}

fn collect_references(
    scope: &Scope,
    of_cell: &impl Fn(&VarDef) -> bool,
    out: &mut Vec<Span>,
    depth: u32,
) {
    if crate::MAX_SCOPE_WALK_DEPTH.exceeded(depth) {
        return;
    }
    for variable in scope.variables.values() {
        if of_cell(variable) {
            out.extend(variable.references.iter().copied());
        }
    }
    for child in &scope.children {
        collect_references(child, of_cell, out, depth + 1);
    }
}

/// The words of the cell whose one word is the definition of `var_def`.
fn cell_words<'a>(
    source: &'a str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &'a AnalysisResult,
    var_def: &VarDef,
) -> Vec<Word<'a>> {
    let undeclared = class_of_undeclared(analysis, var_def);
    if undeclared.is_none()
        && (var_def.definition_span.is_empty()
            || !analysis
                .class_body_spans
                .iter()
                .any(|(_, body)| contains(*body, var_def.definition_span.start())))
    {
        return Vec::new();
    }
    let document = Document::new(source, dialect, analysis);
    let mut words = words_naming(document, &var_def.name);
    let own = words.iter().find(|word| match undeclared {
        Some(class_q) => word.class_q == class_q && word.holder == Holder::Object,
        None => word.span == var_def.definition_span,
    });
    let Some(own) = own else {
        return Vec::new();
    };
    let holder = own.holder;
    let classes = classes_sharing(analysis, &words, own.class_q, holder);
    words.retain(|word| word.holder == holder && classes.contains(&word.class_q));
    words
}

/// The classes among `words` whose variable is the one of `class_q`.
fn classes_sharing<'a>(
    analysis: &AnalysisResult,
    words: &[Word<'a>],
    class_q: &'a str,
    holder: Holder,
) -> Vec<&'a str> {
    let mut found = vec![class_q];
    if holder != Holder::Object {
        return found;
    }
    let hierarchy = analysis.class_hierarchy();
    let one_object_has_both = |a: &str, b: &str| {
        analysis
            .all_classes
            .keys()
            .any(|class| hierarchy.is_subtype(class, a) && hierarchy.is_subtype(class, b))
    };
    let mut next = 0;
    while let Some(known) = found.get(next).copied() {
        next += 1;
        for word in words.iter().filter(|word| word.holder == holder) {
            if !found.contains(&word.class_q) && one_object_has_both(known, word.class_q) {
                found.push(word.class_q);
            }
        }
    }
    found
}

/// Every declaration and link of a variable `name` of an object or a class.
pub(crate) fn words_naming<'a>(document: Document<'a>, name: &str) -> Vec<Word<'a>> {
    let mut words = Vec::new();
    let mut statements = Vec::new();
    for (class_q, class) in &document.analysis.all_classes {
        let Some(grammar) = document.grammar(class_q) else {
            continue;
        };
        for (statement, at) in crate::references::class_definition_statements(
            document.source,
            document.dialect,
            document.analysis,
            class,
        ) {
            statements.push(statement.span);
            let place = Place {
                class_q,
                grammar,
                side: TclOoDefinitionSide::Class,
                private: false,
            };
            declared_words(document, place, (&statement, at), name, &mut words);
        }
    }
    for command in &document.commands() {
        if !statements.contains(&command.span) {
            linked_words(document, command, name, &mut words);
        }
    }
    words.sort_unstable_by_key(|word| (word.span.start(), word.span.end(), word.class_q));
    words
}

/// Where a definition statement stands.
#[derive(Clone, Copy)]
struct Place<'a> {
    class_q: &'a str,
    grammar: &'static DefinitionBodyGrammar,
    side: TclOoDefinitionSide,
    private: bool,
}

/// `variable v` in a class definition, also behind or inside `private`.
fn declared_words<'a>(
    document: Document<'_>,
    place: Place<'a>,
    (statement, at): (&SegmentedCommand, usize),
    name: &str,
    words: &mut Vec<Word<'a>>,
) {
    let dialect = Some(document.dialect.surface_query());
    let Some(member) = statement.texts.get(at).and_then(|word| {
        place
            .grammar
            .tcloo_definition_member(word, place.side, dialect)
    }) else {
        return;
    };
    if member.kind == MemberKind::Wrapper {
        let private = member
            .wrapper_shift
            .is_some_and(|shift| shift.visibility == Some(DeclaredMemberVisibility::Private));
        let inner = Place {
            side: place.side.wrapped_by(member),
            private: place.private || private,
            ..place
        };
        let block = statement
            .argv
            .get(at + 1)
            .filter(|token| statement.argv.len() == at + 2 && token.kind == TokenType::Str);
        if let Some(block) = block {
            let region = crate::references::strip_outer_braces(document.source, block.span);
            for (nested, at) in
                crate::references::definition_statements(document.source, document.dialect, region)
            {
                declared_words(document, inner, (&nested, at), name, words);
            }
        } else {
            declared_words(document, inner, (statement, at + 1), name, words);
        }
        return;
    }
    if !member.all_args_var {
        return;
    }
    let holder = match (place.side, place.private) {
        (TclOoDefinitionSide::Object, _) => Holder::Class,
        (_, true) => Holder::PrivateObject,
        _ => Holder::Object,
    };
    for index in at + 1..statement.argv.len() {
        if let Some((text, token)) = crate::member_sites::literal(statement, index)
            && text == name
        {
            words.push(Word {
                class_q: place.class_q,
                holder,
                span: token.span,
            });
        }
    }
}

/// `my variable v`, `my varname v`, `variable v` and `classvariable v` in a
/// method, and `variable v` where a class sets itself up.
fn linked_words<'a>(
    document: Document<'a>,
    command: &SegmentedCommand,
    name: &str,
    words: &mut Vec<Word<'a>>,
) {
    let offset = command.span.start();
    let Some(class_q) = crate::definition::enclosing_class_at(document.analysis, offset) else {
        return;
    };
    let args: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
    let registry = document.registry;
    let dialect = Some(document.dialect.surface_query());
    let head = command.name();
    let names: Vec<usize> = [ArgRole::VarWrite, ArgRole::VarCell]
        .into_iter()
        .flat_map(|role| registry.arg_indices_for_role(head, &args, role))
        .collect();
    if names.is_empty() {
        return;
    }
    let of_receiver = match document.enclosing_bucket(class_q, offset) {
        crate::definition::MethodBucket::Instance => Holder::Object,
        crate::definition::MethodBucket::Class => Holder::Class,
    };
    let in_method = document.in_member_body(offset);
    let class_scoped = registry.get(head).is_some_and(|spec| {
        spec.traits
            .contains(Traits::CREATES_SCOPE_ALIAS.union(Traits::TCLOO_METHOD_CONTEXT))
    });
    let holder = match registry.alias_frame(head, &args, dialect) {
        Some(AliasFrame::Namespace) if !in_method => Holder::Class,
        Some(AliasFrame::Object | AliasFrame::Namespace) => of_receiver,
        None if class_scoped => Holder::Class,
        None if crate::definition::is_self_dispatch_keyword(head) => of_receiver,
        _ => return,
    };
    for index in names {
        if let Some((text, token)) = crate::member_sites::literal(command, index + 1)
            && text == name
        {
            words.push(Word {
                class_q,
                holder,
                span: token.span,
            });
        }
    }
}
