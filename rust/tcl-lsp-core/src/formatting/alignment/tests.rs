// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker and contributors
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
//! Tables before and after, with the settings that matter.

use tcl_registry::CommandRegistry;

use crate::definition::LspRange;
use crate::formatting::options::{FormatOption, OPTIONS, OptionValue};
use crate::formatting::{FormatterConfig, format_tcl, range_formatting};

const ALIGN: &str = "# tcl-lsp: format alignment=align\n";
const PRESERVE: &str = "# tcl-lsp: format alignment=preserve\n";

/// `source` behind the comment `head`, laid out. A second run must keep it.
fn laid_out(head: &str, source: &str) -> String {
    let registry = CommandRegistry::build_default();
    let config = FormatterConfig::default();
    let once = format_tcl(&format!("{head}{source}"), &config, &registry);
    assert_eq!(format_tcl(&once, &config, &registry), once, "second run");
    once.strip_prefix(head).unwrap_or(&once).to_owned()
}

#[track_caller]
fn check(head: &str, source: &str, expected: &str) {
    assert_eq!(laid_out(head, source), expected);
}

#[test]
fn nothing_is_aligned_by_default() {
    check("", "set a    1\nset name 2\n", "set a 1\nset name 2\n");
}

#[test]
fn a_few_rows_that_are_off_join_the_column() {
    check(
        ALIGN,
        "set host     localhost\nset port     8080\nset user    admin\nset timeout  30\nset x 1\n",
        "set host     localhost\nset port     8080\nset user     admin\nset timeout  30\nset x        1\n",
    );
}

#[test]
fn one_long_name_moves_the_whole_column() {
    check(
        ALIGN,
        "set host localhost\nset port 8080\nset uid  7\nset connection_timeout 30\n",
        "set host               localhost\nset port               8080\nset uid                7\nset connection_timeout 30\n",
    );
}

#[test]
fn a_name_that_widens_too_far_stays_out() {
    check(
        "# tcl-lsp: format alignment=align alignmentMaxWiden=5\n",
        "set host localhost\nset port 8080\nset uid  7\nset connection_timeout 30\n",
        "set host localhost\nset port 8080\nset uid  7\nset connection_timeout 30\n",
    );
}

#[test]
fn lines_without_padding_stay_as_they_are() {
    let source = "set a 1\nset name 2\nset b 3\n";
    check(ALIGN, source, source);
}

#[test]
fn a_heading_and_trailing_comments_follow_their_columns() {
    check(
        ALIGN,
        "\
#   name      size  ;# note
add apple     10    ;# red
add fig       2     ;# small
add pomegranate 300 ;# large
",
        "\
#   name        size ;# note
add apple       10  ;# red
add fig         2   ;# small
add pomegranate 300 ;# large
",
    );
}

#[test]
fn excess_space_in_every_row_is_removed() {
    check(
        "# tcl-lsp: format alignment=align alignmentMaxGap=2\n",
        "set a              1\nset bb             2\nset ccc            3\n",
        "set a   1\nset bb  2\nset ccc 3\n",
    );
}

#[test]
fn every_column_of_a_command_table_is_aligned() {
    check(
        ALIGN,
        "\
mapkey Left   prev  {go back}
mapkey Right  next  {go on}
mapkey Escape cancel  {stop}
mapkey F1  help  {show}
",
        "\
mapkey Left   prev   {go back}
mapkey Right  next   {go on}
mapkey Escape cancel {stop}
mapkey F1     help   {show}
",
    );
}

#[test]
fn numbers_line_up_at_the_point() {
    check(
        ALIGN,
        "\
row 0   0.0       1.0       0.0
row 30  0.5       0.8660254 0.5773503
row 45  0.7071068 0.7071068 1.0
row 150 0.5 -0.8660254 -0.5773503
",
        "\
row 0   0.0       1.0        0.0
row 30  0.5       0.8660254  0.5773503
row 45  0.7071068 0.7071068  1.0
row 150 0.5      -0.8660254 -0.5773503
",
    );
}

#[test]
fn rows_of_a_list_are_a_table_of_their_own() {
    check(
        ALIGN,
        r"set rows [list \
    [list one   1.5 red] \
    [list three 10.25 green] \
    [list five 3.0  blue]]
",
        r"set rows [list \
    [list one   1.5   red] \
    [list three 10.25 green] \
    [list five  3.0   blue]]
",
    );
}

#[test]
fn a_matrix_of_bare_numbers_needs_no_padding() {
    check(
        ALIGN,
        r"set m [list \
    1 2 300 \
    4 50 6 \
    7 8 9 \
    1 1 12]
",
        r"set m [list \
    1 2  300 \
    4 50 6 \
    7 8  9 \
    1 1  12]
",
    );
}

#[test]
fn continued_lines_keep_their_columns() {
    check(
        ALIGN,
        r"button .ok -text   OK \
           -width  10 \
           -command {puts ok} \
           -state  normal
",
        r"button .ok -text    OK \
           -width   10 \
           -command { puts ok } \
           -state   normal
",
    );
}

#[test]
fn a_command_over_several_lines_without_columns_is_laid_out_as_before() {
    check(
        ALIGN,
        "button .ok -text OK \\\n  -width 10 -state normal \\\n  -command {puts ok}\n",
        "button .ok -text OK -width 10 -state normal -command { puts ok }\n",
    );
}

#[test]
fn a_braced_table_changes_only_in_a_block_that_allows_it() {
    let table = "set table {\n    a 1 x\n    bbb 22 yy\n    cc 333 z\n}\n";
    check("# tcl-lsp: format-begin alignment=align\n", table, table);
    check(
        "# tcl-lsp: format-begin alignment=align alignmentBraced=true\n",
        table,
        "set table {\n    a    1 x\n    bbb 22 yy\n    cc 333 z\n}\n",
    );
}

#[test]
fn a_marked_block_is_aligned_without_any_padding() {
    check(
        "",
        "\
set a 1
set name 2
# tcl-lsp: format-begin alignment=align
set a 1
set name 2
# tcl-lsp: format-end
set a 1
set name 2
",
        "\
set a 1
set name 2
# tcl-lsp: format-begin alignment=align
set a    1
set name 2
# tcl-lsp: format-end
set a 1
set name 2
",
    );
}

#[test]
fn preserve_keeps_what_lines_up_and_repairs_nothing() {
    check(
        PRESERVE,
        "set host     localhost\nset port     8080\nset user    admin\nset  x 1\n",
        "set host     localhost\nset port     8080\nset user admin\nset x 1\n",
    );
}

#[test]
fn comments_that_would_pass_the_limit_stay_behind_their_command() {
    check(
        "# tcl-lsp: format alignment=align maxLineLength=45\n",
        "\
set a    1               ;# one two three four five
set bb   2               ;# two
set ccc  {a longer value} ;# three words
",
        "\
set a    1 ;# one two three four five
set bb   2                ;# two
set ccc  {a longer value} ;# three words
",
    );
}

#[test]
fn columns_are_counted_as_on_a_screen() {
    for (name, word, gap) in [
        ("double width", "日本", "   "),
        ("combining", "e\u{301}te\u{301}", "    "),
        ("emoji", "🚀", "     "),
        ("accent", "é", "      "),
    ] {
        let source = format!("set column 1\nset ab     2\nset {word} 3\n");
        let expected = format!("set column 1\nset ab     2\nset {word}{gap}3\n");
        assert_eq!(laid_out(ALIGN, &source), expected, "{name}");
    }
}

#[test]
fn a_tab_reaches_to_the_next_multiple_of_eight() {
    check(
        ALIGN,
        "set a\t\t1\nset longer_name\t2\nset other       3\n",
        "set a           1\nset longer_name 2\nset other       3\n",
    );
}

#[test]
fn blanks_inside_words_are_not_separators() {
    check(
        ALIGN,
        r"set a     x\ \ y
set bbb   {one   ;# two}
set cc  {*}{a   b}
set dd    [list  {x   y}] ;# ends in a backslash \\
",
        r"set a     x\ \ y
set bbb   {one   ;# two}
set cc    {*}{a   b}
set dd    [list  {x   y}] ;# ends in a backslash \\
",
    );
}

#[test]
fn a_row_may_end_before_the_numbers_start() {
    let source = "rec\nrec a 1 2\nrec b 3 4\nrec c 5 6\n";
    check(ALIGN, source, source);
}

#[test]
fn a_line_split_at_the_limit_is_aligned_at_once() {
    let head = "# tcl-lsp: format maxLineLength=63\n# tcl-lsp: format-begin alignment=align\n";
    for gap in ["\t", "     "] {
        check(
            head,
            &format!(
                "puts {{}} -opt [list $arr(a b) -3.50 [cmd [cmd abc 0.5 {{q  r}}] 1247]] \
                 [list{gap}a     654 \\\n  1626]\n"
            ),
            "puts {} -opt \\\n    [list $arr(a b) -3.50 [cmd [cmd abc 0.5 {q  r}] 1247]] \\\n    \
             [list a         654   1626]\n",
        );
    }
}

#[test]
fn a_line_with_several_commands_is_no_row() {
    for count in 2..8 {
        let line = vec!["set v hello"; count].join("; ");
        let source = format!("{line}\nset abc    5\nset abcde  5\n");
        for alignment in ["align", "preserve"] {
            let head = format!(
                "# tcl-lsp: format replaceSemicolonsWithNewlines=false alignment={alignment}\n"
            );
            check(&head, &source, &source);
        }
    }
}

#[test]
fn a_comment_behind_a_word_with_a_tab_follows_it() {
    check(
        ALIGN,
        "set a     1      ;# one\nset b     {p\tq}  ;# two\nset name  2      ;# three\n",
        "set a     1 ;# one\nset b {p\tq} ;# two\nset name  2 ;# three\n",
    );
}

#[test]
fn tabs_indent_a_continued_line_only_behind_tabs() {
    let source = "if {$v} {\n    # tcl-lsp: format-begin alignment=preserve indentStyle=tabs\n    \
                  rec  one    -3.50 \\\n            ccc \"a;  b\"\n}\n";
    let expected = "if {$v} {\n    # tcl-lsp: format-begin alignment=preserve indentStyle=tabs\n    \
                    rec one     -3.50 \\\n            ccc \"a;  b\"\n}\n";
    check("", source, expected);
}

/// A program with the shapes that the options treat differently.
const PROGRAM: &str = r#"proc  f {a  {b 1}} {
    set v hello; set w 1; set d 2
    set abc    5;   # five
    set abcde  5    ;# {five}
    if {$a  == 1} {puts  "a  b"; puts [list a  {b  c}]} else {return  $b}
    # name  value
    opt  -one   1   two
    opt  -three 22 \
         -four  333
}
set lut [list \
    [list 0.5  1.0   -2] \
    [list 10.25 1.0  3] \
]
switch -- $x { a {set y  1; set z 2} default {  } }
expr $a+1 ;   set e {p	q}  ;# tab
"#;

/// The words of `script` and of the scripts and lists in its words.
fn all_words(script: &str) -> Vec<String> {
    script
        .split(|c: char| c.is_whitespace() || "{};\\".contains(c))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

#[test]
fn no_pair_of_options_changes_a_word() {
    let registry = CommandRegistry::build_default();
    let settings: Vec<_> = OPTIONS
        .iter()
        .flat_map(|option| {
            let values: Vec<_> = match option.value {
                OptionValue::Integer(min, max) => vec![min, max.unwrap_or(min * 4)]
                    .into_iter()
                    .map(serde_json::Value::from)
                    .collect(),
                OptionValue::Boolean => vec![true.into(), false.into()],
                OptionValue::Choice(words) => words.iter().map(|word| (*word).into()).collect(),
            };
            let default = (option.get)(&FormatterConfig::default());
            values
                .into_iter()
                .filter(move |value| *value != default)
                .map(move |value| (option, value))
        })
        .collect();
    let format = |source: &str, settings: &[&(&FormatOption, serde_json::Value)]| {
        let mut config = FormatterConfig::default();
        for (option, value) in settings {
            option.set(&mut config, value);
        }
        format_tcl(source, &config, &registry)
    };
    let (shaping, others): (Vec<_>, Vec<_>) = settings
        .iter()
        .partition(|(option, _)| option.setting == "alignment");
    for (at, left) in others.iter().enumerate() {
        for right in &others[at + 1..] {
            if left.0.setting == right.0.setting {
                continue;
            }
            let plain = all_words(&format(PROGRAM, &[left, right]));
            for mode in &shaping {
                let text = format(PROGRAM, &[left, right, mode]);
                let what = [left, right, mode].map(|(option, value)| (option.setting, value));
                assert_eq!(all_words(&text), plain, "{what:?}\n{text}");
            }
        }
    }
}

/// The one edit that formatting `lines` of `source` gives: its lines and text.
fn selection(source: &str, lines: (u32, u32)) -> (u32, u32, String) {
    let range = LspRange {
        start_line: lines.0,
        start_character: 0,
        end_line: lines.1,
        end_character: 1,
    };
    let registry = CommandRegistry::build_default();
    let edits = range_formatting(source, range, &FormatterConfig::default(), &registry);
    let [edit] = &edits[..] else {
        panic!("one edit expected: {edits:?}");
    };
    (
        edit.range.start_line,
        edit.range.end_line,
        edit.new_text.clone(),
    )
}

#[test]
fn a_selection_takes_in_the_table_it_touches() {
    let source = "\
# tcl-lsp: format alignment=align
puts  a

set host localhost
set port 8080
set longer_name 1

puts  b
";
    assert_eq!(
        selection(
            &source
                .replace("host l", "host  l")
                .replace("port 8", "port  8"),
            (4, 4)
        ),
        (
            3,
            6,
            "set host        localhost\nset port        8080\nset longer_name 1\n".to_owned()
        )
    );
}

#[test]
fn a_selection_stops_at_a_formatting_comment() {
    let source = "\
set  x 0
# tcl-lsp: format-begin alignment=align
set a 1
set name 2
# tcl-lsp: format-end
set  y 0
";
    assert_eq!(
        selection(source, (2, 2)),
        (2, 4, "set a    1\nset name 2\n".to_owned())
    );
}

#[test]
fn a_selection_takes_in_a_continued_row_with_a_comment_whole() {
    let source = "\
# tcl-lsp: format alignment=preserve
set a \\
    1 ;# one
set name 2  ;# two
";
    assert_eq!(
        selection(source, (3, 3)),
        (1, 4, "set a 1 ;# one\nset name 2 ;# two\n".to_owned())
    );
}

#[test]
fn a_selection_without_alignment_stays_as_small_as_before() {
    assert_eq!(
        selection("set  a 1\nset  b 2\nset  c 3\n", (1, 1)),
        (1, 2, "set b 2\n".to_owned())
    );
}
