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

//! A rename edits the current text of every file, also just after another file
//! changed and before the first folder scan ends (#3248, #3017).

use crate::common::helpers::{apply_all_edits, rename_edits};
use crate::common::{Lsp, ScratchDir};

struct Program {
    root: ScratchDir,
    texts: [String; 2],
}

const FILES: [&str; 2] = ["a.tcl", "b.tcl"];

impl Program {
    fn new(tag: &str, texts: [&str; 2]) -> Self {
        let root = ScratchDir::at(std::env::temp_dir().join(format!(
            "tcl-lsp-e2e-3248-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos(),
        )));
        std::fs::create_dir_all(&root).expect("root");
        for (name, text) in FILES.iter().zip(texts) {
            std::fs::write(root.join(name), text).expect("file");
        }
        Self {
            root,
            texts: texts.map(str::to_owned),
        }
    }

    fn uri(&self, file: usize) -> String {
        format!("file://{}", self.root.join(FILES[file]).display())
    }

    /// Both files after renaming `old`, asked for in the first line of `from`.
    fn renamed(&self, lsp: &mut Lsp, from: usize, old: &str, new: &str) -> [String; 2] {
        let line = self.texts[from]
            .lines()
            .position(|line| line.contains(old))
            .expect("name");
        let column = self.texts[from]
            .lines()
            .nth(line)
            .unwrap()
            .find(old)
            .unwrap();
        let edits = rename_edits(&lsp.rename(
            &self.uri(from),
            u32::try_from(line).unwrap(),
            u32::try_from(column).unwrap() + 1,
            new,
        ));
        [0, 1].map(|file| {
            edits.get(&self.uri(file)).map_or_else(
                || self.texts[file].clone(),
                |edits| apply_all_edits(edits, &self.texts[file]),
            )
        })
    }

    fn expected(&self, old: &str, new: &str) -> [String; 2] {
        self.texts.each_ref().map(|text| text.replace(old, new))
    }

    fn start(&self) -> Lsp {
        Lsp::at_workspace_root(&self.root)
    }
}

const CASES: [(&str, [&str; 2], &str, &str); 3] = [
    (
        "class",
        [
            "oo::class create ::Widget { method draw {} { return 1 } }\n",
            "set w [::Widget new]\nputs [$w draw]\n",
        ],
        "Widget",
        "Gadget",
    ),
    (
        "proc",
        [
            "namespace eval ::pkg { proc helper {} {} }\n",
            "puts [::pkg::helper]\n",
        ],
        "helper",
        "aide",
    ),
    (
        "variable",
        [
            "namespace eval ::pkg { variable level 1 }\n",
            "puts $::pkg::level\n",
        ],
        "level",
        "depth",
    ),
];

#[test]
fn a_rename_straight_after_an_edit_of_the_other_file_edits_its_new_text_3248() {
    for (tag, texts, old, new) in CASES {
        for from in [0, 1] {
            let mut program = Program::new(tag, texts);
            let mut lsp = program.start();
            for (file, text) in texts.iter().enumerate() {
                lsp.open_ready(&program.uri(file), text);
            }
            let other = 1 - from;
            program.texts[other].insert_str(0, "# a new first line\n");
            lsp.replace_document(&program.uri(other), 2, &program.texts[other]);
            assert_eq!(
                program.renamed(&mut lsp, from, old, new),
                program.expected(old, new),
                "{tag} from {}",
                FILES[from]
            );
        }
    }
}

#[test]
fn a_rename_straight_after_opening_one_file_edits_the_other_3248() {
    for (tag, texts, old, new) in CASES {
        for from in [0, 1] {
            let program = Program::new(tag, texts);
            let mut lsp = program.start();
            lsp.open_document(&program.uri(from), texts[from]);
            assert_eq!(
                program.renamed(&mut lsp, from, old, new),
                program.expected(old, new),
                "{tag} from {}",
                FILES[from]
            );
        }
    }
}
