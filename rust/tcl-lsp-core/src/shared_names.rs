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

//! The variables and properties of objects whose uses stand in several files.
//!
//! A class, its superclass and its `oo::define` extensions share the variables
//! of one object, and an object is configured wherever it is used. A host with
//! a workspace asks here, file by file, for the places that name one of them.
//! Every analysis is one that also holds the classes of the other files
//! ([`tcl_compiler::analyser::Analyser::analyse_in_program`]).

use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::analyser::program_objects::is_in_this_document;
use tcl_lexer::{LineIndex, Span};

use crate::instance_variables;
use crate::member_sites::Document;

/// A variable or a property of the objects of a class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedName {
    /// Which of the two it is.
    pub kind: SharedKind,
    /// The class that declares it, as far as the asking file shows.
    pub class_q: String,
    /// Its name, without a `$` or `-`.
    pub name: String,
}

/// What a [`SharedName`] names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedKind {
    /// The word is `v` or `$v`.
    Variable,
    /// The word is `v` in the declaration and `-v` elsewhere.
    Property,
}

/// The places of one file that name it.
#[derive(Debug, Default)]
pub struct SharedPlaces {
    /// The words, a variable's with its `$`, a property's without its `-`.
    pub spans: Vec<Span>,
    /// A place that may name it, and why nothing proves it.
    pub unclear: Option<(Span, String)>,
}

/// The shared variable or property that the cursor names.
#[must_use]
pub fn shared_name_at(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
) -> Option<SharedName> {
    let line_index = LineIndex::new(source);
    let offset = crate::definition::byte_offset_at(&line_index, source, line, character);
    if let Some((class_q, name)) =
        crate::member_sites::property_at(source, dialect, analysis, offset)
    {
        let kind = SharedKind::Property;
        return Some(SharedName {
            kind,
            class_q,
            name,
        });
    }
    let document = Document::new(source, dialect, analysis);
    let class_q = instance_variables::object_variable_at(document, line, character, offset)?;
    Some(SharedName {
        kind: SharedKind::Variable,
        class_q: class_q.0,
        name: class_q.1,
    })
}

/// The classes that this file shows to have the variable or property `name`.
#[must_use]
pub fn classes_with(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    name: &str,
) -> Vec<String> {
    let document = Document::new(source, dialect, analysis);
    let declared = analysis
        .all_classes
        .iter()
        .filter(|(_, class)| class.properties.contains_key(name))
        .map(|(class_q, _)| class_q.as_str());
    let mut classes: Vec<String> = instance_variables::classes_naming(document, name)
        .chain(declared)
        .map(str::to_owned)
        .collect();
    classes.sort_unstable();
    classes.dedup();
    classes
}

/// The places of this file that name `shared`. `classes` are the classes whose
/// objects have it.
#[must_use]
pub fn places(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    shared: &SharedName,
    classes: &[String],
) -> SharedPlaces {
    let name = shared.name.as_str();
    let mut places = SharedPlaces::default();
    if shared.kind == SharedKind::Property {
        let class_q = shared.class_q.as_str();
        let sites = crate::member_sites::property_sites(source, dialect, analysis, class_q, name);
        places.spans = sites.spans;
        places.unclear = sites.unclear;
        let declared = analysis
            .all_classes
            .get(class_q)
            .and_then(|class| class.properties.get(name));
        places
            .spans
            .extend(declared.map(|property| property.name_span));
    } else {
        let document = Document::new(source, dialect, analysis);
        places.spans = instance_variables::places_in(document, name, classes);
        places.unclear = kept_property(analysis, name, classes)
            .or_else(|| undeclared_use(document, name, classes));
    }
    places.spans.retain(|span| is_in_this_document(*span));
    places.spans.sort_unstable_by_key(|span| span.start());
    places.spans.dedup();
    places
}

/// A method that `oo::objdefine` gives to one object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectMethod {
    /// The variable or the command that names the object, without a `$`.
    pub object: String,
    /// Whether it is a variable.
    pub is_variable: bool,
    /// Whether the object is a class, which every file of a workspace can use.
    pub is_class: bool,
    /// The method's name.
    pub name: String,
}

/// The method of one object that the cursor names.
#[must_use]
pub fn object_method_at(
    source: &str,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
) -> Option<ObjectMethod> {
    let target =
        crate::references::object_method_target_at_cursor(analysis, source, line, character)?;
    Some(ObjectMethod {
        object: target.key().to_owned(),
        is_variable: target.is_on_variable(source),
        is_class: target.class_object(analysis, source).is_some(),
        name: target.method().to_owned(),
    })
}

/// The first place where this file may use `method`, which another file gives
/// to its object.
#[must_use]
pub fn use_of_object_method(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    method: &ObjectMethod,
) -> Option<Span> {
    let simple = tcl_syntax::naming::key_tail;
    let object = simple(&method.object);
    let is_object = |written: &str| match written.strip_prefix('$') {
        Some(variable) => method.is_variable && simple(variable.trim_matches(['{', '}'])) == object,
        None => !method.is_variable && simple(written) == object,
    };
    let extended: Vec<u32> = analysis
        .object_member_state
        .iter()
        .filter(|(key, _)| simple(key) == object)
        .flat_map(|(_, states)| states)
        .flat_map(|state| state.block_offsets.iter().copied())
        .collect();
    let text = |span: Span| source.get(span.as_range()).unwrap_or("");
    Document::new(source, dialect, analysis)
        .commands()
        .iter()
        .find_map(|command| {
            let [head, second, rest @ ..] = command.argv.as_slice() else {
                return None;
            };
            if text(second.span) == method.name && is_object(text(head.span)) {
                return Some(second.span);
            }
            if !extended.contains(&second.span.start()) || !is_object(text(second.span)) {
                return None;
            }
            rest.iter().find_map(|word| {
                let at = u32::try_from(word_in(text(word.span), &method.name)?).ok()?;
                let start = word.span.start() + at;
                let len = u32::try_from(method.name.len()).ok()?;
                Some(Span::new(start, start + len))
            })
        })
}

/// A property that keeps its value in the variable.
fn kept_property(
    analysis: &AnalysisResult,
    name: &str,
    classes: &[String],
) -> Option<(Span, String)> {
    let property = classes
        .iter()
        .filter_map(|class| analysis.all_classes.get(class)?.properties.get(name))
        .find(|property| {
            is_in_this_document(property.name_span) && !(property.has_getter && property.has_setter)
        })?;
    let reason = format!("the property `{name}` keeps its value in this variable.");
    Some((property.name_span, reason))
}

/// A method written here that can use a variable that only another file
/// declares for its class.
fn undeclared_use(
    document: Document<'_>,
    name: &str,
    classes: &[String],
) -> Option<(Span, String)> {
    let declared_here = instance_variables::classes_declaring(document, name);
    classes
        .iter()
        .filter(|class| !declared_here.contains(&class.as_str()))
        .filter_map(|class| document.analysis.all_classes.get(class))
        .filter(|class| class.variables.iter().any(|variable| variable == name))
        .flat_map(|class| {
            let methods = class.methods.values().chain(class.class_methods.values());
            methods
                .chain(&class.constructors)
                .chain(class.destructor.as_ref())
        })
        .filter(|method| is_in_this_document(method.body_span))
        .filter(|method| method.params.iter().all(|param| param.name != name))
        .find_map(|method| {
            let body = document.source.get(method.body_span.as_range())?;
            let at = word_in(body, name)?;
            let start = method.body_span.start() + u32::try_from(at).ok()?;
            let span = Span::new(start, start + u32::try_from(name.len()).ok()?);
            let reason = format!(
                "this method can use the variable `{name}` of its class, which another file \
                 declares."
            );
            Some((span, reason))
        })
}

fn word_in(text: &str, name: &str) -> Option<usize> {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name)
        .map(|(at, _)| at)
        .find(|at| !text[..*at].ends_with(part) && !text[at + name.len()..].starts_with(part))
}
