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
//! `TclOO` programs in two files. Every question must have the answer that the
//! same program gets when it is one file, and a rename must change every place
//! or name the one it can't change.

use std::collections::BTreeSet;
use std::time::Duration;

use serde_json::{Value, json};

use crate::common::helpers::{completion_labels, hover_text, locations, rename_edits};
use crate::common::{Lsp, unique_uri};

const ANIMAL: &str = "oo::class create Animal {
    variable n
    # Make an animal.
    constructor {name {legs 4}} {set n $name}
    # Say something.
    method speak {how args} {return \"$n $how\"}
    method hidden {} {return 1}
    unexport hidden
    method twice {} {return [my speak a][my speak b]}
    classmethod make {name} {return [my new $name]}
}
proc get {} {return [Animal new rex]}
set shared [Animal new rex]
Animal create named rex
";

/// A program and, for each `§` in its second file, how many words a rename
/// there changes. `None` is a refusal.
struct Program {
    library: &'static str,
    main: &'static str,
    renamed: &'static [Option<usize>],
}

const PROGRAMS: &[Program] = &[
    Program {
        library: ANIMAL,
        main: "set a [Animal new rex]\n$a §speak loud x\n",
        renamed: &[Some(4)],
    },
    Program {
        library: ANIMAL,
        main: "Animal create rex rex\nrex §speak loud x\n",
        renamed: &[Some(4)],
    },
    Program {
        library: ANIMAL,
        main: "[Animal new rex] §speak loud x\n",
        renamed: &[Some(4)],
    },
    Program {
        library: ANIMAL,
        main: "[get] §speak loud x\nset g [get]\n$g §speak loud\n",
        renamed: &[Some(5), Some(5)],
    },
    Program {
        library: ANIMAL,
        main: "$shared §speak loud\nnamed §speak loud\n",
        renamed: &[Some(5), Some(5)],
    },
    Program {
        library: ANIMAL,
        main: "set b [Animal §make rex]\n$b §speak loud\n",
        renamed: &[Some(2), Some(4)],
    },
    Program {
        library: ANIMAL,
        main: "set o(x) [Animal new rex]\n$o(x) §speak loud\n",
        renamed: &[Some(4)],
    },
    Program {
        library: ANIMAL,
        main: "oo::class create Dog {
    superclass §Animal
    constructor {name} {next $name 4}
    method speak {how args} {return [next $how]}
    method bark {} {my §speak x; my §hidden; return $n}
}
[Dog new d] §speak x
",
        renamed: &[Some(5), Some(6), Some(3), Some(6)],
    },
    Program {
        library: ANIMAL,
        main: "oo::class create Dog {
    superclass Animal
    variable §n
    method who {} {return $§n}
}
[Dog new d] who
",
        renamed: &[Some(5), Some(5)],
    },
    Program {
        library: ANIMAL,
        main: "oo::define Animal {
    method run {far} {return [my §speak $far]}
    export §hidden
}
oo::define Animal method jog {} {my run 1; my speak 2}
set a [Animal new rex]
$a hidden
$a §run 2
",
        renamed: &[Some(5), Some(4), Some(3)],
    },
    Program {
        library: ANIMAL,
        main: "oo::class create Dog {
    superclass Animal
    forward say my §speak
    filter §twice
    export §hidden
}
",
        renamed: &[Some(4), Some(2), Some(3)],
    },
    Program {
        library: ANIMAL,
        main: "oo::class create Loud {
    method speak {how args} {return [string toupper [next $how]]}
}
oo::define Animal mixin Loud
set a [Animal new x]
$a §speak q
",
        renamed: &[Some(5)],
    },
    Program {
        library: ANIMAL,
        main: "oo::class create Dog {
    superclass Animal
    method go {} {after 0 [callback §speak x]; after 0 [mymethod §speak y]}
}
",
        renamed: &[Some(5), Some(5)],
    },
    Program {
        library: "oo::class create Meta {
    superclass oo::class
    method count {} {return 1}
}
Meta create Made {method hi {} {return hi}}
",
        main: "Made §count\nMeta create Here {method hi {} {}}\nHere §count\n",
        renamed: &[Some(3), Some(3)],
    },
    Program {
        library: "oo::class create Animal {
    classmethod count {} {return 3}
}
",
        main: "oo::class create Dog {
    superclass Animal
    method cl {} {myclass §count}
}
Animal §count
",
        renamed: &[Some(3), Some(3)],
    },
    Program {
        library: "oo::configurable create P {
    property size
    constructor {} {variable size 1}
}
oo::configurable create Q {property wide -get {return 1} -set {}}
",
        main: "set p [P new]\n$p configure -§size 3\nset q [Q new]\n$q configure -§wide\n",
        renamed: &[None, Some(2)],
    },
    Program {
        library: "oo::class create Base {
    # Make one.
    constructor {name} {puts $name}
}
oo::configurable create Sized {property size}
",
        main: "oo::class create Kid {superclass Base}
Base §new a
Kid §create k a
oo::configurable create Wide {superclass Sized; property width}
set w [Wide new]
$w configure -§size 3
$w §destroy
",
        renamed: &[Some(0), Some(0), Some(2), Some(0)],
    },
];

/// What the server says about one place, in lines of the joined program.
#[derive(Debug, PartialEq)]
struct Answers {
    hover: String,
    signature: Value,
    definition: BTreeSet<(u32, u32)>,
    references: BTreeSet<(u32, u32)>,
    completion: Option<Vec<String>>,
    /// `None` when the server refuses.
    renamed: Option<BTreeSet<(u32, u32)>>,
}

/// An open program: its files, each with the line of the joined program at
/// which it starts.
struct Opened {
    lsp: Lsp,
    files: Vec<(String, u32)>,
}

impl Opened {
    fn new(texts: &[String]) -> Self {
        let mut lsp = Lsp::tcl();
        let mut files = Vec::new();
        let mut start = 0;
        for text in texts {
            let uri = unique_uri("tcl");
            let text = match files.last() {
                Some((library, _)) => {
                    let library: &String = library;
                    let name = library.rsplit('/').next().expect("a file name");
                    text.replacen("# source", &format!("source {name}"), 1)
                }
                None => text.clone(),
            };
            lsp.open_ready_lang(&uri, &text, "tcl9.0");
            files.push((uri, start));
            start += u32::try_from(text.lines().count()).expect("a short text");
        }
        for (uri, _) in &files {
            lsp.await_diagnostics(uri);
        }
        Self { lsp, files }
    }

    fn place(&self, uri: &str, range: &Value) -> (u32, u32) {
        let (_, first) = self
            .files
            .iter()
            .find(|(known, _)| known == uri)
            .expect("a file of the program");
        let part = |name| {
            u32::try_from(range["start"][name].as_u64().expect("a position")).expect("a short text")
        };
        (first + part("line"), part("character"))
    }

    fn places(&self, result: &Value) -> BTreeSet<(u32, u32)> {
        locations(result)
            .iter()
            .map(|found| self.place(&found.uri, &found.range))
            .collect()
    }

    /// The answers at a place of the last file.
    fn ask(&mut self, line: u32, character: u32) -> Answers {
        let uri = self.files.last().expect("a file").0.clone();
        let position = json!({
            "textDocument": { "uri": uri },
            "position": { "line": line, "character": character },
        });
        let mut rename = position.clone();
        rename["newName"] = json!("fresh");
        let response =
            self.lsp
                .request_response("textDocument/rename", rename, Duration::from_secs(30));
        let renamed = response.get("error").is_none().then(|| {
            rename_edits(&response["result"])
                .iter()
                .flat_map(|(uri, edits)| edits.iter().map(move |edit| (uri, edit)))
                .map(|(uri, edit)| self.place(uri, &edit["range"]))
                .collect()
        });
        let definition = self.lsp.definition(&uri, line, character);
        let definition = self.places(&definition);
        let references = self.lsp.references(&uri, line, character, true);
        // Within one file, a question from a definition word (`filter m`)
        // leaves the declaration out.
        let references = &self.places(&references) - &definition;
        // The members of an object are few, every other list is long. The
        // variables of the other file are not offered.
        let mut completion = completion_labels(&self.lsp.completion(&uri, line, character));
        completion.retain(|label| !label.starts_with('$'));
        let signature = self.lsp.request("textDocument/signatureHelp", position);
        Answers {
            // A variable's count of references is that of its file.
            hover: hover_text(&self.lsp.hover(&uri, line, character))
                .lines()
                .filter(|line| !line.ends_with("reference(s)"))
                .filter_map(|line| line.split("_inherited").next())
                .map(str::trim)
                .collect(),
            signature: signature["signatures"][0]["label"].clone(),
            definition,
            references,
            completion: (completion.len() < 100).then_some(completion),
            renamed,
        }
    }
}

/// The text without its marks, and the line and character of each mark.
fn unmarked(text: &str) -> (String, Vec<(u32, u32)>) {
    let mut marks = Vec::new();
    for (line, content) in (0..).zip(text.lines()) {
        for (nth, (at, _)) in content.match_indices('§').enumerate() {
            let character = content[..at].chars().count() - nth;
            marks.push((line, u32::try_from(character).expect("a short line")));
        }
    }
    (text.replace('§', ""), marks)
}

#[test]
fn two_files_get_the_answers_of_one() {
    let mut wrong = Vec::new();
    for Program {
        library,
        main,
        renamed,
    } in PROGRAMS
    {
        let (main, marks) = unmarked(&format!("# source\n{main}"));
        assert_eq!(marks.len(), renamed.len(), "{main}");
        let mut one = Opened::new(&[format!("{library}{main}")]);
        let mut two = Opened::new(&[(*library).to_owned(), main.clone()]);
        let lines = u32::try_from(library.lines().count()).expect("a short text");
        for ((line, character), count) in marks.into_iter().zip(*renamed) {
            let mut joined = one.ask(lines + line, character);
            let split = two.ask(line, character);
            // From other files the references also list the calls of the
            // methods that override the one asked for, or that it overrides.
            if let Some(family) = &split.renamed {
                let calls = split.references.intersection(family);
                joined.references.extend(calls);
            }
            if split != joined {
                wrong.push(format!(
                    "{line}:{character} of\n{main}\ntwo: {split:?}\none: {joined:?}"
                ));
            }
            let edits = split.renamed.as_ref().map(BTreeSet::len);
            if edits != *count {
                wrong.push(format!(
                    "{line}:{character} of
{main}
{split:?}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// Two linked files and the message with which a rename in the first one is
/// refused.
fn refusal(library: &str, main: &str) -> (String, String) {
    let (library, marks) = unmarked(library);
    let mut program = Opened::new(&[library, format!("# source\n{main}")]);
    let uri = program.files[0].0.clone();
    let (line, character) = marks[0];
    let error = program.lsp.rename_error(&uri, line, character, "fresh");
    let message = error["message"].as_str().unwrap_or_default().to_owned();
    (message, program.files[1].0.clone())
}

#[test]
fn a_method_of_one_object_stays_when_another_file_uses_it() {
    for (library, main, line) in [
        (
            "oo::object create p\noo::objdefine p method §hi {} {}\n",
            "\np hi\n",
            3,
        ),
        (
            "set o [oo::object new]\noo::objdefine $o method §hi {} {}\n",
            "$o hi\n",
            2,
        ),
        (
            "oo::object create p\noo::objdefine p method §hi {} {}\n",
            "oo::objdefine p {method go {} {my hi}}\n",
            2,
        ),
    ] {
        let (message, uri) = refusal(library, main);
        assert!(
            message.contains(&format!("line {line} of {uri}")),
            "{message}"
        );
    }
}

#[test]
fn a_call_that_only_the_other_file_makes_doubtful_stops_a_rename() {
    let (message, _) = refusal(
        "oo::class create C {method §g {} {}}\nset a [C new]\noo::copy $a named\n",
        "named g\n",
    );
    assert!(
        message.contains("nothing proves which class `named`"),
        "{message}"
    );
    let (message, _) = refusal(
        "oo::define [oo::class create C] method §b {} {}\n",
        "[C new] b\n",
    );
    assert!(
        message.contains("may give it to the object later"),
        "{message}"
    );
}

/// The other file gives a script whose `return` decides the class.
#[test]
fn a_script_from_the_other_file_stops_a_rename() {
    for body in ["if {$f} $s", "if {$f} {eval $s}", "time $s"] {
        for (maker, call) in [
            ("proc make", "make"),
            ("oo::class create F {method make", "[F new] make"),
        ] {
            let end = if call == "make" { "" } else { "}" };
            let (message, uri) = refusal(
                &format!(
                    "oo::class create A {{method §m {{}} {{}}}}\n\
                     oo::class create B {{method m {{}} {{}}}}\n\
                     {maker} {{f s}} {{{body}\nreturn [A new]}}{end}\n"
                ),
                &format!("set o [{call} 1 {{return [B new]}}]\n$o m\n"),
            );
            let names_the_call = message.contains(&format!("line 3 of {uri}"));
            assert!(
                names_the_call || message.contains("class is not tracked"),
                "{maker} {body}: {message}"
            );
        }
    }
}

#[test]
fn only_linked_files_share_the_objects_of_a_variable() {
    let (main, marks) = unmarked("# source\n$§o m\n");
    let mut program = Opened::new(&[
        "oo::class create C {method m {} {}}\nset o [C new]\n".to_owned(),
        main,
    ]);
    let (line, character) = marks[0];
    let hover = program.ask(line, character + 2).hover;
    assert!(hover.contains("::C::m"), "{hover}");

    let other = unique_uri("tcl");
    program.lsp.open_ready_lang(&other, "$o m\n", "tcl9.0");
    assert_eq!(hover_text(&program.lsp.hover(&other, 0, 3)), "");
}

#[test]
fn a_class_created_twice_is_renamed_from_either_definition() {
    let library = "oo::class create §C {method m {} {}}\nC destroy\n\
                   oo::class create §C {method m {} {}}\n";
    let (library, marks) = unmarked(library);
    let mut program = Opened::new(&[library, "# source\n[C new] m\n".to_owned()]);
    let uri = program.files[0].0.clone();
    for (line, character) in marks {
        let edits = rename_edits(&program.lsp.rename(&uri, line, character, "Fresh"));
        assert_eq!(
            edits.values().map(Vec::len).sum::<usize>(),
            4,
            "line {line}"
        );
    }
}

#[test]
fn a_caret_after_the_name_renames_in_every_file() {
    let library = "proc foo§ {a} {}\noo::class create C§ {method m {} {}}\n";
    let (library, marks) = unmarked(library);
    let mut program = Opened::new(&[library, "# source\nfoo 1\nC create x\n".to_owned()]);
    let uri = program.files[0].0.clone();
    for (line, character) in marks {
        let edits = rename_edits(&program.lsp.rename(&uri, line, character, "fresh"));
        assert_eq!(edits.len(), 2, "line {line}: {edits:?}");
    }
}

#[test]
fn a_list_of_methods_in_another_file_stops_a_rename_that_exports_one() {
    let (message, _) = refusal(
        "oo::class create C {method §Hid {} {}}\n",
        "puts [llength [info class methods C]]\n",
    );
    assert!(
        message.contains("can be called from outside its object"),
        "{message}"
    );
}

#[test]
fn a_word_that_only_looks_like_a_procedure_renames_nothing() {
    let (library, marks) = unmarked("proc lib {} {puts §lib}\n");
    let mut program = Opened::new(&[library, "# source\nproc p {} {lib}\np\n".to_owned()]);
    let uri = program.files[0].0.clone();
    let (line, character) = marks[0];
    let answer = program.lsp.rename(&uri, line, character, "fresh");
    assert!(answer.is_null(), "{answer}");
}

#[test]
fn every_refusal_names_its_file_and_line() {
    let class = "oo::class create C {method §go {} {puts g}}\n";
    for (more, line) in [
        ("oo::define C deletemethod go\n", 2),
        ("oo::define C renamemethod go went\n", 2),
        ("proc run {o m} {$o $m}\nrun [C new] go\n", 2),
        ("proc run {o m} {\n$o $m\n}\nrun [C new] go\n", 3),
        ("set l [list [C new]]\n[lindex $l 0] go\n", 3),
    ] {
        let (message, _) = refusal(&format!("{class}{more}"), "# nothing\n");
        assert!(
            message.contains(&format!(", line {line})")),
            "{more}{message}"
        );
    }
}

#[test]
fn a_call_on_an_object_of_the_other_files_class_stops_a_rename() {
    let library = "oo::class create A {method sum {} {puts a}}\n".to_owned();
    let (main, marks) = unmarked(
        "# source\noo::class create B {method §sum {} {puts b}}\nset o [A new]\n$o sum\n\
         set o [B new]\nset o [A new]\n",
    );
    let mut program = Opened::new(&[library, main]);
    let uri = program.files[1].0.clone();
    let (line, character) = marks[0];
    let error = program.lsp.rename_error(&uri, line, character, "fresh");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(message.contains("line 4"), "{message}");
}

#[test]
fn a_refusal_names_the_file_that_causes_it() {
    let computed = "set n old\nnamespace eval $n {}\n";
    let (message, _) = refusal("namespace eval §old {proc p {} {}}\n", computed);
    assert!(message.contains(".tcl, line 3)"), "{message}");
}

#[test]
fn a_helper_file_without_the_name_of_a_class_can_stop_its_rename() {
    for (helper, call) in [
        (
            "proc add {cls n} {oo::define $cls method $n {} {}}\n",
            "add C foo",
        ),
        ("proc add {cls} {$cls create x}\n", "add C"),
        (
            "proc add {cls} {return [info class methods $cls]}\n",
            "add C",
        ),
        (
            "proc add {cls} {oo::class create D [list superclass $cls]}\n",
            "add C",
        ),
        (
            "proc add {o cls} {info object isa typeof $o $cls}\n",
            "add [C new] C",
        ),
    ] {
        let class = format!("oo::class create §C {{method q {{}} {{}}}}\n{call}\n");
        let (message, _) = refusal(&class, helper);
        assert!(message.contains("cannot rename `C`"), "{helper}{message}");
    }
}

/// #3758: the file that calls the method writes only the class's own name, a
/// file between them makes that enough.
#[test]
fn a_computed_call_on_a_class_from_another_namespace_stops_a_rename() {
    let export = "namespace eval app {namespace export A*}\n";
    let class = "oo::class create ::app::Animal {method §speak {} {return s}}\n";
    let (library, marks) = unmarked(&format!("{export}{class}"));
    let (line, character) = marks[0];
    let main = "# source\nset o [Animal new]\nset p spe\n$o ${p}ak\n";
    for between in [
        "namespace import ::app::*",
        "foreach n {app} {namespace import ::${n}::*}",
        "namespace eval zoo {namespace import ::app::*; namespace export *}\n\
         namespace import ::zoo::*",
        "namespace path ::app",
        "namespace unknown {apply {args {uplevel 1 ::app::$args}}}",
        "rename ::app::Animal ::Animal",
    ] {
        let between = format!("# source\n{between}\n");
        let mut program = Opened::new(&[library.clone(), between.clone(), main.to_owned()]);
        let uri = program.files[0].0.clone();
        let error = program.lsp.rename_error(&uri, line, character, "fresh");
        let message = error["message"].as_str().unwrap_or_default();
        let name = program.files[2].0.rsplit('/').next().expect("a file name");
        assert!(
            message.contains(&format!("{name}, line 4")),
            "{between}{error}"
        );
    }
}

/// In the calling file `§` marks the cursor, in the library the definition.
#[test]
fn a_definition_finds_the_class_that_another_file_changes() {
    for (library, main) in [
        (
            "oo::class create Dog {method §old {q} {}}\n",
            "oo::define Dog renamemethod §old new\n",
        ),
        (
            "oo::class create Dog {method §old {q} {}}\n",
            "oo::define Dog {\n    deletemethod §old\n}\n",
        ),
        (
            "oo::class create Base {classmethod §mk {kind} {}}\n",
            "Base §mk z\noo::define Base method more {} {}\n",
        ),
        (
            "oo::class create Base {self method §mk {kind} {}}\n",
            "Base §mk z\noo::define Base method more {} {}\n",
        ),
        (
            "oo::class create Base {classmethod §mk {kind} {}}\n",
            "oo::class create Kid {superclass Base}\nKid §mk z\noo::define Kid method more {} {}\n",
        ),
    ] {
        let (library, declared) = unmarked(library);
        let (main, cursor) = unmarked(main);
        let mut lsp = Lsp::tcl();
        let (library_uri, main_uri) = (unique_uri("tcl"), unique_uri("tcl"));
        lsp.open_ready(&library_uri, &library);
        lsp.open_ready(&main_uri, &main);
        let found = locations(&lsp.definition(&main_uri, cursor[0].0, cursor[0].1));
        assert_eq!(found.len(), 1, "{main}: {found:?}");
        assert_eq!(found[0].uri, library_uri, "{main}");
        let start = json!({"line": declared[0].0, "character": declared[0].1});
        assert_eq!(found[0].range["start"], start, "{main}");
    }
}

/// `M` and the class that another file makes through `N`, a class below `M`,
/// without a file that loads the others. `main.tcl` doesn't name `M`.
#[test]
fn a_class_made_through_another_class_stops_a_rename_wherever_that_stands() {
    let maker = "oo::class create M {superclass oo::class; method §old {} {}}\n";
    let (maker, at) = unmarked(maker);
    let (line, character) = at[0];
    let below = "oo::class create N {superclass M}\n";
    for (place, library, middle, before) in [
        ("lib.tcl", format!("{maker}{below}"), "", ""),
        ("mid.tcl", maker.clone(), below, ""),
        ("main.tcl", maker.clone(), "", below),
    ] {
        for made in [
            "N create C {self method other {} {my old}}\n",
            "N create C {}\noo::define C self method other {} {my old}\n",
            "N create C {self method old {} {next}}\n",
            "N create C {}\noo::objdefine C unexport old\n",
            "N new {self unexport old}\n",
        ] {
            let files = [
                library.clone(),
                middle.to_owned(),
                format!("{before}{made}"),
            ];
            let mut program = Opened::new(&files);
            let uri = program.files[0].0.clone();
            let error = program.lsp.rename_error(&uri, line, character, "fresh");
            let message = error["message"].as_str().unwrap_or_default();
            assert!(
                message.contains("cannot rename `old`"),
                "{place}: {made}{error}"
            );
        }
    }
}
