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

use tcl_ide_f5::bigip::folding_ranges;
use tcl_ide_symbols::folding::FoldKind;

const SAMPLE: &str = "\
auth password-policy {
    lockout-duration 10
}
net self-allow {
    defaults {
        tcp:443
    }
}
sys diags ihealth {
    user admin
}
ltm pool /Common/p1 {
    members {
        1.2.3.4:80 { }
    }
}
ltm rule /Common/r {
    when HTTP_REQUEST {
        log local0. \"$M$mn$9uYx+bTjLD8YSGZA=\"
    }
}
";

/// `(start_line, end_line)` pairs for every region fold, in order.
fn regions(source: &str) -> Vec<(u32, u32)> {
    folding_ranges(source)
        .into_iter()
        .filter(|range| range.kind == FoldKind::Region)
        .map(|range| (range.start_line, range.end_line))
        .collect()
}

#[test]
fn folds_stanzas_and_their_nested_blocks() {
    super::install_surfaces();
    let folds = regions(SAMPLE);
    assert!(folds.contains(&(11, 14)), "pool stanza missing: {folds:?}");
    assert!(
        folds.contains(&(12, 13)),
        "members block missing: {folds:?}"
    );
    for (index, outer) in folds.iter().enumerate() {
        for inner in &folds[index + 1..] {
            let disjoint = inner.0 > outer.1 || outer.0 > inner.1;
            let nested = (outer.0 <= inner.0 && inner.1 <= outer.1)
                || (inner.0 <= outer.0 && outer.1 <= inner.1);
            assert!(disjoint || nested, "partial overlap {outer:?} / {inner:?}");
        }
    }
}

#[test]
fn folds_tcl_inside_an_embedded_rule() {
    super::install_surfaces();
    let folds = regions(SAMPLE);
    assert!(folds.contains(&(16, 19)), "rule stanza missing: {folds:?}");
    assert!(folds.contains(&(17, 18)), "when block missing: {folds:?}");
}

#[test]
fn single_line_block_does_not_fold() {
    super::install_surfaces();
    assert!(regions("ltm pool /Common/p {\n    1.2.3.4:80 { }\n}\n").contains(&(0, 1)));
    assert_eq!(regions("x { }\n"), [] as [(u32, u32); 0]);
}

#[test]
fn braces_in_comments_and_strings_do_not_unbalance_the_scan() {
    super::install_surfaces();
    let source = "\
# a stray { in a comment
ltm virtual /Common/v {
    description \"unbalanced } in a string\"
    destination /Common/1.2.3.4:80
}
";
    assert_eq!(regions(source), vec![(1, 3)]);
}

#[test]
fn unbalanced_input_degrades_quietly() {
    super::install_surfaces();
    assert_eq!(
        regions("ltm pool /Common/p {\n    members {\n"),
        [] as [(u32, u32); 0]
    );
    assert_eq!(
        regions("}\nltm pool /Common/p {\n    a 1\n}\n"),
        vec![(1, 2)]
    );
}

#[test]
fn comment_blocks_fold_like_the_tcl_provider() {
    super::install_surfaces();
    let source = "# one\n# two\n# three\nltm node /Common/n {\n    address 1.2.3.4\n}\n";
    let folds = folding_ranges(source);
    assert!(
        folds.iter().any(|range| {
            range.kind == FoldKind::Comment && (range.start_line, range.end_line) == (0, 2)
        }),
        "{folds:?}"
    );
}

#[test]
fn comment_blocks_in_extracted_tmsh_stanzas_fold_at_absolute_lines() {
    super::install_surfaces();
    let source = "ltm pool /Common/p {\n    members {\n        # pool note one\n        # pool note two\n        /Common/n:80 { address 10.0.0.1 }\n    }\n}\n";
    let folds = folding_ranges(source);
    assert!(folds.iter().any(|range| {
        range.kind == FoldKind::Comment && (range.start_line, range.end_line) == (2, 3)
    }));
}

#[test]
fn comment_blocks_in_embedded_irules_fold_but_data_does_not() {
    super::install_surfaces();
    let source = "ltm rule /Common/r {\n    when HTTP_REQUEST {\n        set result [switch $kind {\n            alpha {\n                # rule note one\n                # rule note two\n                log local0. \"# data\"\n            }\n        }]\n    }\n}\nltm pool /Common/p {\n    description {\n        # braced data\n        # remains data\n    }\n}\n";
    let folds = folding_ranges(source);
    assert!(
        folds.iter().any(|range| {
            range.kind == FoldKind::Comment && (range.start_line, range.end_line) == (4, 5)
        }),
        "embedded iRule comments missing: {folds:?}"
    );
    assert!(
        !folds.iter().any(|range| {
            range.kind == FoldKind::Comment && (range.start_line, range.end_line) == (14, 15)
        }),
        "braced tmsh data became comments: {folds:?}"
    );
}

#[test]
fn stanza_ending_at_eof_stays_in_bounds() {
    super::install_surfaces();
    let base = "ltm pool /Common/p1 {\n    members {\n        1.2.3.4:80 { }\n    }\n}";
    for source in [base.to_owned(), format!("{base}\n")] {
        let line_count = u32::try_from(source.split('\n').count()).expect("line count fits u32");
        let folds = folding_ranges(&source);
        assert!(!folds.is_empty(), "expected stanza folds for {source:?}");
        for range in &folds {
            assert!(
                range.end_line < line_count,
                "fold {}..{} ends past the last line (line_count {line_count})",
                range.start_line,
                range.end_line,
            );
            assert!(
                range.start_line < range.end_line,
                "degenerate fold {range:?}"
            );
        }
    }
}
