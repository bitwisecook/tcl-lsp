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

//! Hover, completion and signature help for `TclOO`: the words of a class
//! definition, the members they name, and calls on an object however the
//! script reaches it (#3615, #3617, #3618).
//!
//! In every program `|` marks the cursor.

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_lsp_core::{completion, hover, signature_help};
use tcl_registry::CommandRegistry;

struct Cursor {
    source: String,
    line: u32,
    character: u32,
    analysis: AnalysisResult,
    registry: CommandRegistry,
}

fn at(program: &str) -> Cursor {
    let offset = program.find('|').expect("a cursor");
    let source = program.replacen('|', "", 1);
    let before = &source[..offset];
    let mut analyser = Analyser::new();
    Cursor {
        line: u32::try_from(before.matches('\n').count()).unwrap(),
        character: u32::try_from(before.len() - before.rfind('\n').map_or(0, |i| i + 1)).unwrap(),
        analysis: analyser.analyse(&source, "tcl9.0").clone(),
        registry: CommandRegistry::build_default(),
        source,
    }
}

impl Cursor {
    fn items(&self) -> Vec<completion::CompletionItem> {
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        completion::completions(
            &self.source,
            self.line,
            self.character,
            &self.analysis,
            Some(&self.registry),
            None,
            profile,
        )
    }

    fn labels(&self) -> Vec<String> {
        self.items().into_iter().map(|item| item.label).collect()
    }

    fn hover(&self) -> String {
        hover::hover(
            &self.source,
            self.line,
            self.character,
            &self.analysis,
            Some(&self.registry),
        )
        .map_or_else(String::new, |hover| hover.value)
    }

    fn signature(&self) -> Option<(String, u32)> {
        let help = signature_help::signature_help(
            &self.source,
            self.line,
            self.character,
            &self.analysis,
            Some(&self.registry),
        )?;
        Some((help.signatures[0].label.clone(), help.active_parameter))
    }
}

const CLASSES: &str = "\
oo::class create Animal {
    # Make an animal.
    constructor {name {legs 4}} {variable n $name}
    # Say something.
    method speak {how args} {return $how}
    method hidden {} {return 1}
    unexport hidden
    self method make {name} {return [my new $name]}
}
oo::class create Dog {
    superclass Animal
    constructor {name} {next $name}
    method fetch {what} {return $what}
}
";

fn with_classes(rest: &str) -> Cursor {
    at(&format!("{CLASSES}{rest}"))
}

#[test]
fn a_definition_word_has_its_own_help() {
    for (program, word, definer) in [
        (
            "oo::class create C {\n    vari|able n\n}\n",
            "variable",
            "oo::define",
        ),
        (
            "oo::class create C {\n    unexp|ort m\n}\n",
            "unexport",
            "oo::define",
        ),
        (
            "oo::class create C\noo::define C superc|lass D\n",
            "superclass",
            "oo::define",
        ),
        (
            "oo::class create C {\n    self ex|port m\n}\n",
            "export",
            "oo::objdefine",
        ),
        (
            "oo::class create C {self {mix|in M}}\n",
            "mixin",
            "oo::objdefine",
        ),
        (
            "oo::objdefine $o {\n    meth|od m {} {}\n}\n",
            "method",
            "oo::objdefine",
        ),
    ] {
        let hover = at(program).hover();
        assert!(
            hover.starts_with(&format!("**`{word}`** in a definition (`{definer}`)")),
            "{program}: {hover}"
        );
    }
    let command = at("proc m {} {\n    vari|able n\n}\n").hover();
    assert!(command.contains("built-in command"), "{command}");
}

#[test]
fn a_definition_body_offers_its_words_first() {
    let mut items = at("oo::class create C {\n    |\n}\n").items();
    items.sort_by_key(|item| item.sort_text.clone().unwrap_or_else(|| item.label.clone()));
    let first: Vec<&str> = items
        .iter()
        .take(5)
        .map(|item| item.label.as_str())
        .collect();
    assert_eq!(
        first,
        [
            "classmethod",
            "constructor",
            "definitionnamespace",
            "deletemethod",
            "destructor"
        ]
    );
    let variable = items.iter().filter(|item| item.label == "variable").count();
    assert_eq!(variable, 1, "the command of the same name is hidden");

    for (program, offered, absent) in [
        ("oo::class create C {superc|}\n", "superclass", "class"),
        ("oo::objdefine $o {\n    cl|\n}\n", "class", "classmethod"),
        (
            "oo::class create C {\n    self me|\n}\n",
            "method",
            "memory",
        ),
        (
            "oo::class create C\noo::define C self |\n",
            "forward",
            "superclass",
        ),
        (
            "oo::class create C\noo::define C private me|\n",
            "method",
            "memory",
        ),
    ] {
        let labels = at(program).labels();
        assert!(
            labels.iter().any(|label| label == offered),
            "{program}: {labels:?}"
        );
        assert!(
            !labels.iter().any(|label| label == absent),
            "{program}: {labels:?}"
        );
    }
}

#[test]
fn a_definition_word_offers_the_names_it_takes() {
    for (rest, expected) in [
        ("oo::class create E {superclass An|}\n", &["Animal"][..]),
        ("oo::class create E {\n    mixin |\n}\n", &["Animal", "Dog"]),
        ("oo::define Dog superclass ::An|\n", &["Animal"]),
        ("oo::define Dog export hi|\n", &["hidden"]),
        ("oo::define Dog filter sp|\n", &["speak"]),
        ("oo::define Dog deletemethod |\n", &["fetch"]),
        ("oo::define Dog renamemethod |\n", &["fetch"]),
        ("oo::define Dog renamemethod fetch sp|\n", &[]),
        ("oo::define Animal self unexport ma|\n", &["make"]),
        (
            "set d [Dog new a]\noo::objdefine $d export hi|\n",
            &["hidden"],
        ),
    ] {
        assert_eq!(with_classes(rest).labels(), expected, "{rest}");
    }
}

#[test]
fn a_class_offers_what_makes_its_objects() {
    let mut items = with_classes("Animal |\n").items();
    items.sort_by(|a, b| a.label.cmp(&b.label));
    let items: Vec<(&str, &str)> = items
        .iter()
        .map(|item| (item.label.as_str(), item.detail.as_deref().unwrap_or("")))
        .collect();
    assert!(
        items.contains(&("create", "create name name {legs 4}")),
        "{items:?}"
    );
    assert!(items.contains(&("new", "new name {legs 4}")), "{items:?}");
    assert!(items.iter().any(|(label, _)| *label == "make"), "{items:?}");
}

#[test]
fn a_property_accessor_offers_the_properties() {
    const PROPERTIES: &str = "oo::configurable create P {\n    property colour\n    property size -kind readable\n    method m {} {MY}\n}\nset p [P new]\n";
    for (rest, expected) in [
        ("$p configure |\n", &["-colour", "-size"][..]),
        ("$p configure -c|\n", &["-colour"]),
        ("$p configure -colour red -s|\n", &["-size"]),
    ] {
        let program = format!("{PROPERTIES}{rest}");
        assert_eq!(at(&program).labels(), expected, "{rest}");
    }
    let inside = PROPERTIES.replace("MY", "my configure -s|");
    assert_eq!(at(&inside).labels(), ["-size"]);
    let value = at(&format!("{PROPERTIES}$p configure -colour -|\n")).labels();
    assert!(!value.iter().any(|label| label == "-colour"), "{value:?}");
}

#[test]
fn signature_help_reads_the_member_that_runs() {
    for (rest, label, active) in [
        ("Dog new |\n", "Dog new name", 0),
        ("Dog create rex |\n", "Dog create rex name", 0),
        ("Animal new a |\n", "Animal new name ?legs 4?", 1),
        ("Animal make |\n", "Animal make name", 0),
        (
            "[Animal make a] speak |\n",
            "[Animal make a] speak how args",
            0,
        ),
        (
            "oo::define Dog method m {} {\n    my speak |\n}\n",
            "my speak how args",
            0,
        ),
        (
            "oo::define Dog method m {} {\n    [self] speak |\n}\n",
            "[self] speak how args",
            0,
        ),
        (
            "oo::define Dog method speak {how} {\n    next |\n}\n",
            "next how args",
            0,
        ),
    ] {
        assert_eq!(
            with_classes(rest).signature(),
            Some((label.to_owned(), active)),
            "{rest}"
        );
    }
}

#[test]
fn hover_shows_the_signature_and_the_comment_of_a_method() {
    let method = with_classes("set d [Dog new a]\n$d spe|ak hi\n").hover();
    assert!(method.contains("method speak {how args}"), "{method}");
    assert!(method.contains("Say something."), "{method}");
    let constructor = with_classes("Animal ne|w a\n").hover();
    assert!(
        constructor.contains("constructor {name {legs 4}}"),
        "{constructor}"
    );
    assert!(constructor.contains("Make an animal."), "{constructor}");
}

/// Every way a script commonly reaches an object, with the call at the end.
const REACHES: &[(&str, &str)] = &[
    ("a variable", "set d [Dog new a]\n$d"),
    ("a created command", "Dog create rex a\nrex"),
    ("an array element", "set a(1) [Dog new a]\n$a(1)"),
    ("a call that makes it", "[Dog new a]"),
    (
        "a procedure's result",
        "proc get {} {return [Dog new a]}\n[get]",
    ),
    (
        "a procedure's last command",
        "proc get {} {Dog new a}\nset d [get]\n$d",
    ),
    ("a class method's result", "set d [Animal make a]\n$d"),
    ("a class method called in place", "[Animal make a]"),
    (
        "a method that returns its object",
        "oo::define Dog method me {} {return [self]}\nset d [Dog new a]\n[$d me]",
    ),
    ("a copy of the variable", "set d [Dog new a]\nset e $d\n$e"),
    (
        "both branches of an if",
        "if {$x} {set d [Dog new a]} else {set d [Dog new b]}\n$d",
    ),
];

#[test]
fn an_object_is_known_however_the_script_reaches_it() {
    for (reach, call) in REACHES {
        let labels = with_classes(&format!("{call} |\n")).labels();
        assert!(
            labels.iter().any(|label| label == "speak"),
            "{reach}: {labels:?}"
        );
        assert!(
            labels.len() < 10,
            "{reach}: only its methods, not {}",
            labels.len()
        );

        let hover = with_classes(&format!("{call} spe|ak hi\n")).hover();
        assert!(
            hover.contains("method speak {how args}"),
            "{reach}: {hover}"
        );

        let signature = with_classes(&format!("{call} speak |\n")).signature();
        let label = signature.map(|(label, _)| label).unwrap_or_default();
        assert!(label.ends_with("speak how args"), "{reach}: {label}");
    }
}

#[test]
fn a_method_of_one_object_calls_those_of_its_class() {
    let body = |call: &str| {
        with_classes(&format!(
            "set d [Dog new a]\noo::objdefine $d {{\n    method Own {{}} {{}}\n    method twice {{}} {{\n        {call}\n    }}\n}}\n"
        ))
    };
    let labels = body("my |").labels();
    for method in ["speak", "Own", "twice"] {
        assert!(
            labels.iter().any(|label| label == method),
            "{method}: {labels:?}"
        );
    }
    let hover = body("my spe|ak hi").hover();
    assert!(hover.contains("method speak {how args}"), "{hover}");
    let label = body("my speak |").signature().map(|(label, _)| label);
    assert!(label.is_some_and(|label| label.ends_with("speak how args")));
}
