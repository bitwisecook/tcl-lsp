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

//! The value-transfer design's CLI witnesses: the `tcl explore` and
//! `tcl opt` evidence for its programs, driven through the built `tcl`
//! binary rather than the library directly. Separate from
//! `rust/tcl-cli/tests/cli.rs`, which the diagnostic policy's work edits.

use std::path::{Path, PathBuf};
use std::process::Command;

/// An `XDG_CONFIG_HOME` for one spawn that names no directory — unique to
/// the spawn and never created — so no `tcl-lsp/config.ini` can be found
/// under it: the global policy layer every verb resolves is empty, and a
/// developer's own `config.ini` cannot change what these witnesses see.
fn absent_config_home() -> PathBuf {
    static SPAWNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let spawn = SPAWNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "value-transfers-cli-tests-{}-{spawn}",
        std::process::id()
    ))
}

/// The built `tcl` binary, isolated from the machine's global configuration.
fn tcl() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tcl"));
    command.env("XDG_CONFIG_HOME", absent_config_home());
    command
}

/// Run the built `tcl` binary with `args`, returning captured stdout text.
fn run_tcl(args: &[&str]) -> String {
    let output = tcl()
        .args(args)
        .output()
        .expect("failed to spawn tcl binary");
    assert!(
        output.status.success(),
        "tcl {args:?} exited {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("utf-8 stdout")
}

/// The route tally, read from `tcl explore --show sccp`: two fused
/// `expr` statements are two expression entries, one nesting a
/// direct-routed `string length`, so `direct 1 · expression 2 ·
/// implementation 0`.
#[test]
fn explore_sccp_prints_the_route_tally() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set r [expr {\"x\"}]; set n [expr {[string length abcdef] * 2}]}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(text.contains("r#1 = const('x')"), "{text}");
    assert!(text.contains("n#1 = const(12)"), "{text}");
    assert!(
        text.contains("routes entered: direct 1 · expression 2 · implementation 0"),
        "{text}"
    );
}

/// `tcl explore --show sccp` prints the
/// folded type a route's representation evidence states, beside the
/// value, and says nothing where a route states none. `binary format` is
/// the interface page's program (2) — `h#1 = const('ABCDEF')` typed
/// `bytearray (constructed)` — read beside `format`'s `string
/// (constructed)` and `list`'s `list (constructed)` so "types" is
/// not one route's alone; a plain literal constructs nothing and prints
/// no type line at all.
#[test]
fn explore_sccp_prints_folded_types() {
    let binary = run_tcl(&[
        "explore",
        "--source",
        "set h [binary format H* 414243444546]",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(binary.contains("h#1 = const('ABCDEF')"), "{binary}");
    assert!(binary.contains("type: bytearray (constructed)"), "{binary}");

    let format = run_tcl(&[
        "explore",
        "--source",
        "set s [format %d 5]",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(format.contains("s#1 = const(5)"), "{format}");
    assert!(format.contains("type: string (constructed)"), "{format}");

    let list = run_tcl(&[
        "explore",
        "--source",
        "set l [list a b c]",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(list.contains("l#1 = const('a b c')"), "{list}");
    assert!(list.contains("type: list (constructed)"), "{list}");

    let literal = run_tcl(&[
        "explore",
        "--source",
        "set n 5",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(literal.contains("n#1 = const(5)"), "{literal}");
    assert!(!literal.contains("type:"), "{literal}");
}

/// The `tcl explore` witnesses — program (3)'s `incr` route
/// twice, a release-ambiguous decline, and `llength`'s direct route — each
/// hand-verified and pinned here. The decline was
/// `f5-irules`'s until ruling 8 gave iRules its declared 8.4 base: it now
/// folds `incr` over `010` to 9, as tclsh 8.4 does, and `tk`, a profile
/// that declares no release, is the one that declines.
#[test]
fn explore_sccp_prints_the_route_of_each_statement() {
    let program_three = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set n 1; incr n; incr n 2; return $n}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(program_three.contains("n#3 = const(4)"), "{program_three}");
    assert_eq!(
        program_three
            .matches("route incr: direct cell-increment (registry)")
            .count(),
        2,
        "{program_three}"
    );
    assert_eq!(
        program_three.matches("· answer: evaluated").count(),
        2,
        "{program_three}"
    );

    let leading_zero = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set z 010; incr z}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
        "--dialect",
        "tk",
    ]);
    assert!(
        leading_zero.contains("· answer: declined: release-ambiguous: numeral-grammar"),
        "{leading_zero}"
    );
    let irules = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set z 010; incr z}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
        "--dialect",
        "f5-irules",
    ]);
    assert!(irules.contains("z#2 = const(9)"), "{irules}");

    let llength = run_tcl(&[
        "explore",
        "--source",
        "set r [llength {a b}]",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(
        llength.contains("route llength: direct list-length (registry)"),
        "{llength}"
    );
}

/// An iRules pure function folds through its registry-owned route over the
/// shared core the simulator runs: `b64encode abc` in `RULE_INIT` is
/// `YWJj`, and the statement names the route; `lset` writes the list it
/// computes.
#[test]
fn explore_sccp_folds_the_irules_cores_and_the_list_cell_updates() {
    let irules = run_tcl(&[
        "explore",
        "--dialect",
        "f5-irules",
        "--source",
        "when RULE_INIT {set h [b64encode abc]}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(irules.contains("h#1 = const('YWJj')"), "{irules}");
    assert!(
        irules.contains("route b64encode: direct base64-encode (registry)"),
        "{irules}"
    );
    let lset = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set l {a b c}; lset l 1 B; return $l}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(lset.contains("l#2 = const('a B c')"), "{lset}");
    assert!(
        lset.contains("route lset: direct list-set (registry)"),
        "{lset}"
    );
}

/// `tcl explore --show sccp --text` lists what a statement stores on each
/// completion path: `lassign` over an array `c` stores its first target and
/// stops, and over a place whose kind is not proven it may stop at any of its
/// targets, which its existence transfer lists beside the normal path.
#[test]
fn explore_sccp_prints_what_each_completion_path_stores() {
    let array = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {array set c {k keep}; set a old; lassign {new second} a c}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(
        array.contains("· answer: evaluated: error after 1 store"),
        "{array}"
    );
    assert!(
        array.contains("· path error after 1 store: write a = new"),
        "{array}"
    );
    assert!(
        array.contains("· path normal: write c(k) = keep"),
        "a statement that stores on its normal path alone lists that one:\n{array}"
    );

    let unproven = run_tcl(&[
        "explore",
        "--source",
        "proc p {c} {set a old; if {$c} {set b 1}; lassign {x y} a b}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(
        unproven.contains("· path normal: write a = x; write b = y"),
        "{unproven}"
    );
    assert!(
        unproven.contains("· path error: bind a as scalar; may-bind b as scalar"),
        "{unproven}"
    );
}

/// The existence branch decides inside the
/// fixed point — `unset x` leaves `x` provably unbound, so `[info exists
/// x]` folds `False` as an ordinary `Applied` branch — and the `if`'s
/// true block (`puts yes`) is outside `executable blocks`.
#[test]
fn explore_sccp_prints_the_existence_branch_decided() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set x 1; unset x; if {[info exists x]} {puts yes}}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(
        text.contains("branch entry_1: False") && text.contains("condition: [info exists x]"),
        "the existence branch decides inside the fixed point:\n{text}"
    );
    assert!(
        text.contains("executable blocks: entry_1, exit_5, if_end_2, if_next_4"),
        "the true block is outside executable blocks:\n{text}"
    );
    assert!(
        !text.contains("if_then_3"),
        "the if's true block never appears:\n{text}"
    );
}

/// A `foreach` or `lmap` over a list the rung proves empty binds nothing, so
/// a read after it is read before set — from the same fact that folds
/// `[info exists x]` there (#2441); a loop that may run, and a name bound
/// before the loop, stay clean.
#[test]
fn diag_reads_the_variable_of_a_loop_over_an_empty_list() {
    let w210_lines = |source: &str, dialect: &str| -> Vec<u64> {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter_map(|(line, _, code)| (code == "W210").then_some(line))
            .collect()
    };
    let in_proc = |body: &str| format!("proc p {{c l}} {{\n    {body}\n}}\np 0 a\n");
    for dialect in ["tcl8.6", "tcl9.0"] {
        let report = "proc p {} {\n    foreach x {} {}\n    if {[info exists x]} { puts yes }\n    \
                      puts $x\n}\nforeach y {} {}\nputs $y\n";
        assert_eq!(w210_lines(report, dialect), [4, 7], "{dialect}: {report}");
        for (body, expected) in [
            ("foreach x {} {}; puts $x", &[2][..]),
            ("lmap x {} {}; puts $x", &[2]),
            ("foreach {x y} {} {}; puts $y", &[2]),
            ("set e {}; foreach x $e {}; puts $x", &[2]),
            ("foreach x {} {}; if {$c} {set x 1}; puts $x", &[2]),
            ("set x 1; foreach x {} {}; puts $x", &[]),
            ("foreach x {a} {}; puts $x", &[]),
            ("foreach x $l {}; puts $x", &[]),
            ("foreach x {} {}; set x 2; puts $x", &[]),
        ] {
            let source = in_proc(body);
            assert_eq!(
                w210_lines(&source, dialect),
                expected,
                "{dialect}: {source}"
            );
        }
    }
}

/// `tcl opt --profile full --dialect tcl8.6` forwards program
/// (3)'s constant return into its call site (O100 / O103).
#[test]
fn opt_forwards_program_three() {
    let out = run_tcl(&[
        "opt",
        "--source",
        "proc p {} {set n 1; incr n; incr n 2; return $n}\nputs [p]",
        "--profile",
        "full",
        "--dialect",
        "tcl8.6",
    ]);
    assert!(out.contains("puts 4"), "{out}");
}

/// A value-position cell update whose read the host statement does
/// not hold keeps its store — `set n 1` stays ahead of `set result [incr
/// n]` rather than being read by a join the optimiser cannot see through.
#[test]
fn opt_keeps_the_store_behind_a_nested_increment() {
    let out = run_tcl(&[
        "opt",
        "--source",
        "proc p {} {set n 1; set result [incr n]; puts $result; puts $n}\np",
        "--profile",
        "full",
        "--dialect",
        "tcl8.6",
    ]);
    assert!(out.contains("set n 1"), "{out}");
}

/// #2214: a `::`-qualified global a nested `incr` writes is a
/// global write in its procedure's summary, so `set hits 0` and `puts
/// $hits` around `bump`'s `[incr ::hits]` are both kept — the program
/// prints `1` under `tclsh8.4` to `tclsh9.1`, as the original does.
#[test]
fn opt_keeps_a_global_a_nested_increment_writes() {
    let source = "set hits 0\nproc bump {} {set y [incr ::hits]; return $y}\nbump\nputs $hits\n";
    let out = run_tcl(&["opt", "--source", source, "--profile", "full"]);
    assert!(out.contains("set hits 0"), "{out}");
    assert!(out.contains("puts $hits"), "{out}");
}

/// #2305, #2370: at the top level of the root namespace `go`, `::go` and
/// `::::go` name one variable, so a write through one spelling is seen by a
/// read through another, by the constant and by a test's narrowing alike.
/// `argv` is empty when tclsh runs the file, so each conditional write runs.
#[test]
fn root_frame_spellings_of_one_variable_see_each_others_writes() {
    let programs = [
        "set go 1\nif {[llength $argv] == 0} { set ::go 0 }\nif {$go} {puts a} else {puts b}\n",
        "set go 1\nif {[llength $argv] == 0} { set ::::go 0 }\nif {$go} {puts a} else {puts b}\n",
        "set go 1\nif {[llength $argv] == 0} { set go 0 }\nif {$::go} {puts a} else {puts b}\n",
        "set z a\nset ::z c\nset w $z\nputs $w\n",
        "set ::z a\nset z c\nset w $::z\nputs $w\n",
        "set a(k) a\nset ::a(k) c\nputs $a(k)\n",
        "proc foo {} {}\nset ::g 5\nfoo\nif {$g} {puts yes}\n",
        "proc foo {} {}\nset g 5\nfoo\nputs $::g\n",
        "set z [lindex $argv 0]\nif {$z eq \"\"} {\n    set ::z c\n    if {$z eq \"c\"} {puts changed} else {puts same}\n}\n",
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for program in programs {
            rewrite_behaves_alike(program, series, &tclsh);
        }
    }
    for program in programs {
        let found = diagnostics_at(program, "tcl8.6", &[]);
        assert!(
            !found
                .iter()
                .any(|(_, _, code)| ["I230", "W210", "W211"].contains(&code.as_str())),
            "{program}\n{found:?}"
        );
    }

    // Another namespace's variable and a procedure's local stay distinct.
    let distinct = "set go 1\nif {[llength $argv] == 0} { set ::tcl::go 0 }\nif {$go} {puts a} else {puts b}\n";
    let found = diagnostics_at(distinct, "tcl8.6", &[]);
    assert!(
        found
            .iter()
            .any(|(line, _, code)| *line == 3 && code == "I230"),
        "{found:?}"
    );
    let local = "proc p {} {\n    set z a\n    set ::z c\n    set w $z\n    puts $w\n}\np\n";
    assert!(
        statements_of(&opt_under(local, "8.6")).contains("puts a"),
        "{local}"
    );
}

/// A command substitution in an assignment's target word runs before the
/// store, so its writes reach every later read (#2339). The braced target is
/// the control: its `[incr i]` is literal text and never runs.
#[test]
fn opt_keeps_what_an_assignment_target_word_writes() {
    let programs = [
        "proc p {} {\n set i 0\n set a([incr i]) 5\n if {$i == 0} {return zero} else {return nonzero}\n}\nputs [p]\n",
        "proc p {} {set i 0; set a([incr i]) 5; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set a([incr i]) [expr {1+1}]; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set \"a([incr i])\" 5; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set a([string length [incr i]]) 5; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set a([incr i]) 5; set a(x) 1; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set a(1) 0; incr a([incr i]); return $i/$a(1)}\nputs [p]\n",
        "set i 0\nset a([incr i]) 5\nputs $i\n",
        "proc p {} {set i 0; set {a([incr i])} 5; return $i}\nputs [p]\n",
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for source in programs {
            rewrite_behaves_alike(source, series, &tclsh);
        }
    }
}

/// The value-transfer design's executable example, whose one home is
/// the compiler's test fixtures.
const TENANT_PACK: &str =
    include_str!("../../tcl-compiler/tests/fixtures/value_transfers/tenant.tclspec");

/// The example's three spellings: its own name, the rename, and the
/// subcommand form whose operand sits one word later.
const TENANT_SPELLINGS: [&str; 3] = ["tenant::label", "tenant::tag", "tenant label"];

/// A scratch workspace named `name` whose `.tcl-lsp/` directory holds
/// `pack`, the one pack the CLI then discovers from its working directory,
/// or nothing.
fn scratch_workspace(name: &str, pack: Option<&str>) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("value-transfers-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".tcl-lsp")).expect("a scratch workspace");
    if let Some(pack) = pack {
        std::fs::write(root.join(".tcl-lsp").join("tenant.tclspec"), pack).expect("the pack");
    }
    root
}

/// [`run_tcl`] with `workspace` as the working directory, so the pack in
/// its `.tcl-lsp/` is the one discovered.
fn run_tcl_in(workspace: &Path, args: &[&str]) -> String {
    let output = tcl()
        .current_dir(workspace)
        .args(args)
        .output()
        .expect("failed to spawn tcl binary");
    assert!(
        output.status.success(),
        "tcl {args:?} exited {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("utf-8 stdout")
}

/// The three spellings, one statement each: `set a [tenant::label acme]`,
/// `set b [tenant::tag acme]`, `set c [tenant label acme]`.
fn one_statement_per_spelling(statement: impl Fn(char, &str) -> String) -> String {
    ['a', 'b', 'c']
        .into_iter()
        .zip(TENANT_SPELLINGS)
        .map(|(variable, spelling)| statement(variable, spelling))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `tcl explore --show sccp --text` over one assignment per spelling in
/// `workspace`: each variable holds `tenant:acme`, from the implementation
/// route, and every answer is evaluated.
fn assert_the_explorer_folds(workspace: &Path) {
    let source = one_statement_per_spelling(|variable, spelling| {
        format!("set {variable} [{spelling} acme]")
    });
    let explored = run_tcl_in(
        workspace,
        &[
            "explore",
            "--source",
            &source,
            "--show",
            "sccp",
            "--text",
            "--no-colour",
        ],
    );
    for (variable, spelling) in ['a', 'b', 'c'].into_iter().zip(TENANT_SPELLINGS) {
        let head = spelling.split(' ').next().expect("a head");
        assert!(
            explored.contains(&format!("{variable}#1 = const('tenant:acme')")),
            "{spelling}:\n{explored}"
        );
        assert!(
            explored.contains(&format!("route {head}: implementation tenant.label.v1")),
            "{spelling}:\n{explored}"
        );
    }
    assert_eq!(
        explored.matches("· answer: evaluated").count(),
        3,
        "{explored}"
    );
    assert!(explored.contains("implementation 3"), "{explored}");
}

/// The completion test on the CLI and the pack surfaces
/// (`docs/design/compiler/value-transfers.md` § *The completion test*),
/// beside `the_completion_test_needs_no_consumer_edit` in the compiler
/// witnesses: the executable example's three spellings, from a workspace
/// pack alone, fold `acme` to `tenant:acme` in `tcl explore`, make the
/// condition over it constant in `tcl diag` (I230) and forward the constant
/// in `tcl opt` (O100). `tcl spec export`'s canonical pack and a studio
/// form edit of each declaration keep all three evaluators — the renderer
/// writes a `-native` placeholder for the body it cannot draw, and the
/// studio carries the author's own bytes forward over it — and each folds
/// again from its own workspace. A workspace without the pack folds
/// nothing.
#[test]
fn the_completion_test_reaches_every_surface() {
    let workspace = scratch_workspace("fixture", Some(TENANT_PACK));
    assert_the_explorer_folds(&workspace);
    let conditions = one_statement_per_spelling(|_, spelling| {
        format!("if {{[{spelling} acme] eq \"tenant:acme\"}} {{puts yes}} else {{puts no}}")
    });
    let diagnosed = run_tcl_in(&workspace, &["diag", "--source", &conditions]);
    assert_eq!(
        diagnosed.matches("I230").count(),
        3,
        "every condition is constant:\n{diagnosed}"
    );
    let forwarded = one_statement_per_spelling(|variable, spelling| {
        format!("set {variable} [{spelling} acme]; puts ${variable}")
    });
    let opt_with = |extra: &[&str]| {
        let head = ["opt", "--source", forwarded.as_str(), "--profile", "full"];
        run_tcl_in(&workspace, &[head.as_slice(), extra].concat())
    };
    let optimised = opt_with(&["--dialect", "tcl8.6"]);
    assert_eq!(
        optimised.matches("puts tenant:acme").count(),
        3,
        "{optimised}"
    );
    assert!(optimised.contains("O100"), "{optimised}");
    // The body's `string cat` raises before 8.6, so with no release named
    // the rewrite has no answer every release shares (#2373).
    let unnamed = opt_with(&[]);
    assert_eq!(unnamed.trim_end(), forwarded, "{unnamed}");

    let bare = scratch_workspace("bare", None);
    let explored = run_tcl_in(
        &bare,
        &[
            "explore",
            "--source",
            "set r [tenant::label acme]",
            "--show",
            "sccp",
            "--text",
            "--no-colour",
        ],
    );
    assert!(explored.contains("r#1 = overdefined"), "{explored}");
    assert!(
        explored.contains("implementation 0") && !explored.contains("tenant:acme"),
        "{explored}"
    );

    let exported = run_tcl_in(&workspace, &["spec", "export", ".tcl-lsp/tenant.tclspec"]);
    assert_eq!(
        exported
            .matches("evaluate -implementation tenant.label.v1")
            .count(),
        3,
        "{exported}"
    );
    let from_export = scratch_workspace("exported", Some(&exported));
    assert_the_explorer_folds(&from_export);

    let mut store = tcl_spec_studio::store::PackStore::from_source(TENANT_PACK);
    // A declared implementation's body is not on the spec, so the draft names
    // `semantics` as the part it cannot recover and the renderer writes the
    // `-native` placeholder in its place: the loss is stated, never silent,
    // and the studio's carry-forward below is what keeps the body.
    let drafted = store.draft("tenant::label").expect("tenant::label").clone();
    assert!(
        drafted[tcl_spec_studio::draft::UNRENDERABLE_KEY]
            .as_array()
            .is_some_and(|lost| lost.iter().any(|key| key == "semantics")),
        "{drafted:?}"
    );
    let rendered = tcl_spec_studio::render_spectcl::render_pack(&[drafted], "tenant");
    assert!(
        rendered.contains("semantics -native tenant::label::semantics"),
        "{rendered}"
    );
    for name in ["tenant::label", "tenant::tag", "tenant"] {
        let mut edited = store.draft(name).expect(name).clone();
        edited.insert("return_type".to_owned(), serde_json::json!("String"));
        let write = store.set_command(name, &edited, false);
        assert!(
            write.dropped.is_empty(),
            "{name}: {:?}\n{}",
            write.dropped,
            store.source()
        );
    }
    let studio = store.source().to_owned();
    assert_eq!(
        studio
            .matches("evaluate -implementation tenant.label.v1")
            .count(),
        3,
        "{studio}"
    );
    assert!(!studio.contains("-native"), "{studio}");
    let from_studio = scratch_workspace("studio", Some(&studio));
    assert_the_explorer_folds(&from_studio);

    for root in [workspace, bare, from_export, from_studio] {
        let _ = std::fs::remove_dir_all(root);
    }
}

/// The releases the oracle runs, oldest first.
const RELEASES: [&str; 5] = ["8.4", "8.5", "8.6", "9.0", "9.1"];

/// Run `script` from a file under `tclsh`: whether it exited cleanly and
/// what it printed. A script run from a file exits non-zero on an error,
/// where one read from stdin does not.
fn run_tclsh(tclsh: &str, script: &str) -> Option<(bool, String)> {
    let output = run_tclsh_file(Path::new(tclsh), script)?;
    Some((
        output.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}

fn run_tclsh_file(tclsh: &Path, script: &str) -> Option<tcl_test_support::ScriptOutcome> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "value-transfers-cli-{}-{}.tcl",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::write(&path, script).ok()?;
    // Tcl reads a script in the system encoding, which follows the locale.
    let output = Command::new(tclsh)
        .arg(&path)
        .env("LC_ALL", "C.UTF-8")
        .output();
    let _ = std::fs::remove_file(&path);
    let output = output.ok()?;
    Some(tcl_test_support::ScriptOutcome {
        exit_code: output.status.code(),
        stdout: output.stdout,
        stderr: output.stderr,
    })
}

/// Every release from `first` on with its reference interpreter, oldest
/// first, as the shared oracle lookup finds it
/// ([`tcl_test_support::witness_tclsh`]): a release with none fails the test
/// where `TCL_LSP_REQUIRE_TCLSH` requires it, and is reported as skipped
/// otherwise.
fn tclshs_from(first: &str) -> Vec<(&'static str, String)> {
    RELEASES
        .iter()
        .filter(|&&series| series >= first)
        .filter_map(|&series| {
            let version = tcl_dialect::TclVersion::from_version_string(series)?;
            let tclsh = tcl_test_support::witness_tclsh(version)?;
            Some((series, tclsh.path.to_string_lossy().into_owned()))
        })
        .collect()
}

/// Program (4): a `switch` over the string two appends build, whose `baz`
/// arm no run reaches.
const PROGRAM_FOUR_BUILD: &str = "set acc \"\"; append acc foo; append acc bar\n";

/// Program (4)'s arms: `default` is the one that runs.
const PROGRAM_FOUR_ARMS: &str = "{\n    baz     { puts never }\n    default { puts always }\n}\n";

/// The shared-body arms: `baz` passes its body on with a bare `-`, the one
/// spelling every release reads alike, to `qux`'s, which never runs either.
const PROGRAM_FOUR_SHARED: &str =
    "{\n    baz     -\n    qux     { puts never }\n    default { puts always }\n}\n";

/// `(line, column, code)` of every diagnostic `tcl diag` reports for
/// `source` under `dialect`, with `enable` turned on.
fn diagnostics_at(source: &str, dialect: &str, enable: &[&str]) -> Vec<(u64, u64, String)> {
    let mut args = vec!["diag", "--json", "--source", source, "--dialect", dialect];
    for code in enable {
        args.extend(["--enable", code]);
    }
    let output = tcl()
        .args(&args)
        .output()
        .expect("failed to spawn tcl binary");
    // `tcl diag` exits 1 when it reports a warning or an error, 0 otherwise.
    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "tcl {args:?} exited {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    report
        .as_array()
        .expect("a report per input")
        .iter()
        .flat_map(|file| file["diagnostics"].as_array().expect("diagnostics").iter())
        .map(|diagnostic| {
            (
                diagnostic["line"].as_u64().expect("a line"),
                diagnostic["column"].as_u64().expect("a column"),
                diagnostic["code"].as_str().expect("a code").to_owned(),
            )
        })
        .collect()
}

/// Program (4) yields I231 on the dead arm for every form of `switch`,
/// through the shipped binary: `tcl diag` reports the arm — `baz`'s pattern
/// at line 3, and `qux`'s at line 4 in the shared-body form — and `tcl opt
/// --profile full` folds the `switch` to `puts always`, which prints
/// `always` under every tclsh release that has the form, as the original
/// does. `-nocase` is 8.5's: a profile that may be 8.4 reports no arm and
/// keeps the statement, and tclsh 8.4 rejects the option.
#[test]
fn program_four_reaches_diag_and_opt_in_every_form() {
    let forms = [
        (
            "exact",
            format!("switch -- $acc {PROGRAM_FOUR_ARMS}"),
            "8.4",
        ),
        (
            "-glob",
            format!("switch -glob -- $acc {PROGRAM_FOUR_ARMS}"),
            "8.4",
        ),
        (
            "-regexp",
            format!("switch -regexp -- $acc {PROGRAM_FOUR_ARMS}"),
            "8.4",
        ),
        (
            "-nocase",
            format!("switch -nocase -- $acc {PROGRAM_FOUR_ARMS}"),
            "8.5",
        ),
        (
            "shared body",
            format!("switch -- $acc {PROGRAM_FOUR_SHARED}"),
            "8.4",
        ),
    ];
    for (form, switch, first) in forms {
        let source = format!("{PROGRAM_FOUR_BUILD}{switch}");
        let dead: &[u64] = if form == "shared body" { &[3, 4] } else { &[3] };
        let found = diagnostics_at(&source, "tcl8.6", &[]);
        for &line in dead {
            assert!(
                found.contains(&(line, 5, "I231".to_owned())),
                "{form}: I231 on line {line}: {found:?}\n{source}"
            );
        }
        let optimised = run_tcl(&[
            "opt",
            "--source",
            &source,
            "--profile",
            "full",
            "--dialect",
            "tcl8.6",
        ]);
        let statements: String = optimised
            .lines()
            .filter(|line| !line.starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            statements.contains("puts always")
                && !statements.contains("puts never")
                && !statements.contains("switch")
                && optimised.contains("O112"),
            "{form}:\n{optimised}"
        );
        for (series, tclsh) in tclshs_from(first) {
            for program in [source.as_str(), optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, "always\n".to_owned())),
                    "{form} under tclsh{series}:\n{program}"
                );
            }
        }
    }

    let nocase = format!("{PROGRAM_FOUR_BUILD}switch -nocase -- $acc {PROGRAM_FOUR_ARMS}");
    for dialect in ["tcl8.4", "tk"] {
        assert!(
            !diagnostics_at(&nocase, dialect, &[])
                .iter()
                .any(|(_, _, code)| code == "I231"),
            "{dialect}: no selection is made"
        );
        let kept = run_tcl(&[
            "opt",
            "--source",
            &nocase,
            "--profile",
            "full",
            "--dialect",
            dialect,
        ]);
        assert!(kept.contains("switch -nocase"), "{dialect}:\n{kept}");
    }
    if let Some((_, tclsh)) = tclshs_from("8.4")
        .into_iter()
        .find(|(series, _)| *series == "8.4")
    {
        assert_eq!(
            run_tclsh(&tclsh, &nocase).map(|(ran, _)| ran),
            Some(false),
            "tclsh8.4 rejects -nocase"
        );
    }
}

/// `tcl explore --show sccp --text` prints the selection the solver makes
/// at an opaque `switch`: over program (4)'s `-glob` form the selected arm
/// and the arm whose body runs are both `default`, with a line naming
/// `baz`'s arm as never selected; a subject that matches names the arm; a
/// subject of two members names one per member; an arm that passes its body
/// on with `-` selects one arm and runs another's; and nothing prints where
/// no selection is made — a parameter subject, and a quoted or braced `-`
/// body under 9.1, which reads two ways there.
#[test]
fn explore_sccp_prints_the_selection() {
    let explore = |source: &str, dialect: &str| {
        run_tcl(&[
            "explore",
            "--source",
            source,
            "--show",
            "sccp",
            "--text",
            "--no-colour",
            "--dialect",
            dialect,
        ])
    };
    let glob = explore(
        &format!("{PROGRAM_FOUR_BUILD}switch -glob -- $acc {PROGRAM_FOUR_ARMS}"),
        "tcl8.6",
    );
    assert!(glob.contains("selection: default"), "{glob}");
    assert!(glob.contains("bodies: default"), "{glob}");
    assert!(glob.contains("arm never selected: baz"), "{glob}");

    let matched = explore(
        "set s foobar\nswitch -glob -- $s {\n    foo*    { puts a }\n    default { puts d }\n}\n",
        "tcl8.6",
    );
    assert!(matched.contains("selection: arm 0"), "{matched}");
    assert!(matched.contains("bodies: arm 0"), "{matched}");

    let finite = explore(
        "proc p {c} {\n    if {$c} { set s foo } else { set s bar }\n    \
         switch -glob -- $s {\n        foo     { puts a }\n        bar     { puts b }\n        \
         default { puts d }\n    }\n}\n",
        "tcl8.6",
    );
    assert!(finite.contains("selection: arm 1, arm 0"), "{finite}");

    let passed_on = explore(
        "set s abc\nswitch -glob -- $s {\n    a*      -\n    b*      { puts ab }\n    \
         default { puts d }\n}\n",
        "tcl9.1",
    );
    assert!(passed_on.contains("selection: arm 0"), "{passed_on}");
    assert!(passed_on.contains("bodies: arm 1"), "{passed_on}");

    let parameter = explore(
        "proc p {x} {\n    switch -glob -- $x {\n        a*      { puts a }\n        \
         default { puts d }\n    }\n}\n",
        "tcl8.6",
    );
    assert!(!parameter.contains("selection:"), "{parameter}");

    let delimited = "set s abc\nswitch -glob -- $s a* {-} b* { puts ab } default { puts d }\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let read = explore(delimited, dialect);
        assert!(read.contains("selection: arm 0"), "{dialect}: {read}");
    }
    for dialect in ["tcl9.1", "tk"] {
        let declined = explore(delimited, dialect);
        assert!(!declined.contains("selection:"), "{dialect}: {declined}");
    }
}

/// A list a builder returns is a container W230 counts: `lrange`, `lreverse`,
/// `lrepeat`, `concat` and `join` each answer on their value route, as each
/// release computes them, and a procedure that shadows the builder is not
/// read as it.
#[test]
fn diag_counts_the_list_a_builder_returns() {
    let reads = "lindex $l 9\nputs [lindex $l 9]\n";
    // (builder, first series that has it)
    let builders = [
        ("lrange {a b c d e} 0 2", "8.4"),
        ("lreverse {c b a}", "8.5"),
        ("lrepeat 3 a", "8.5"),
        ("concat a { b c }", "8.4"),
        ("join {{a b} c}", "8.4"),
    ];
    // (program, first series, past the end where `010` is octal): `010` is 8
    // up to 8.6 and 10 from 9.0, so the `lrange` read is past the end, and
    // W230 reports it, from 9.0 only, and the `lrepeat` read before 9.0 only.
    let release = [
        (
            "set l [lrange {a b c d e f g h i j k l} 010 end]\nputs [lindex $l 3]\n",
            "8.4",
            false,
        ),
        ("set l [lrepeat 010 a]\nputs [lindex $l 9]\n", "8.5", true),
    ];
    let shadowed = "namespace eval shadow {\n    proc lrange {args} { return {a b c d e f g h i j} }\n    proc run {} {\n        set l [lrange {a b c d e} 0 2]\n        puts [lindex $l 9]\n    }\n}\nshadow::run\n";
    let bounds = |program: &str, dialect: &str| {
        diagnostics_at(program, dialect, &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W230")
            .map(|(line, _, _)| line)
            .collect::<Vec<_>>()
    };
    for (series, tclsh) in tclshs_from("8.4") {
        let dialect = format!("tcl{series}");
        for (builder, first) in builders {
            if series < first {
                continue;
            }
            let program = format!("set l [{builder}]\n{reads}");
            assert_eq!(
                run_tclsh(&tclsh, &program),
                Some((true, "\n".to_owned())),
                "{series}: {program}"
            );
            assert_eq!(bounds(&program, &dialect), [2, 3], "{dialect}: {program}");
        }
        for (program, first, past_when_octal) in release {
            if series < first {
                continue;
            }
            let past = (series < "9.0") == past_when_octal;
            let printed = run_tclsh(&tclsh, program).expect("tclsh runs");
            assert!(printed.0, "{series}: {program}");
            assert_eq!(printed.1 == "\n", past, "{series}: {program}");
            assert_eq!(
                bounds(program, &dialect),
                if past { vec![2] } else { vec![] },
                "{dialect}: {program}"
            );
        }
        assert_eq!(run_tclsh(&tclsh, shadowed), Some((true, "j\n".to_owned())));
        assert!(bounds(shadowed, &dialect).is_empty(), "{dialect}");
    }
}

/// `lrepeat` with a count of 0 raises on 8.5 and is the empty list from 8.6,
/// so its route answers only under a release that decides it.
#[test]
fn diag_reads_an_empty_lrepeat_only_where_the_release_returns_it() {
    let program = "set l [lrepeat 0 a]\nputs <[lindex $l 0]>\n";
    for (series, tclsh) in tclshs_from("8.5") {
        let returns = series >= "8.6";
        let ran = run_tclsh(&tclsh, program).expect("tclsh runs");
        assert_eq!(ran.0, returns, "{series}: {ran:?}");
        let dialect = format!("tcl{series}");
        let reported = diagnostics_at(program, &dialect, &[])
            .into_iter()
            .any(|(line, _, code)| code == "W230" && line == 2);
        assert_eq!(reported, returns, "{dialect}");
    }
}

/// The two applied-reachability consumers through `tcl diag`: a loop whose
/// header the solver decides is W240 or W241 where W242 hinted at its
/// counter, and an iRule's `HTTP::header` after a `HTTP::respond` in an arm
/// that never runs draws no IRULE1201, where one after a live respond does.
#[test]
fn diag_reads_the_decided_loop_header_and_the_dead_respond() {
    let loops = "set n 0\nwhile {$n} {puts \"never runs\"}\nset go 1\nwhile {$go} {puts x}\n\
                 proc p {n} {\n    set i 0\n    while {$i < $n} {puts $i}\n}\n";
    let found = diagnostics_at(loops, "tcl8.6", &["W242"]);
    for expected in [(2, 7, "W240"), (4, 7, "W241"), (7, 11, "W242")] {
        assert!(
            found.contains(&(expected.0, expected.1, expected.2.to_owned())),
            "{expected:?} in {found:?}"
        );
    }
    assert_eq!(
        found.iter().filter(|(_, _, code)| code == "W242").count(),
        1,
        "the decided headers draw no W242: {found:?}"
    );

    let dead = "when HTTP_REQUEST {\n    if {0} { HTTP::respond 200 }\n    \
                HTTP::header insert X-Custom val\n}\n";
    let live = "when HTTP_REQUEST {\n    if {[HTTP::method] eq \"GET\"} { HTTP::respond 200 }\n    \
                HTTP::header insert X-Custom val\n}\n";
    let irules = |source: &str| {
        diagnostics_at(source, "f5-irules", &[])
            .into_iter()
            .filter(|(_, _, code)| code == "IRULE1201")
            .count()
    };
    assert_eq!(irules(dead), 0);
    assert_eq!(irules(live), 1);
}

/// A literal element no write made is read before it is set although
/// another element of its array is set; an element a whole-array, computed,
/// linked or creating write may have made is not (#2374).
#[test]
fn diag_reads_an_element_no_write_made() {
    let w210_lines = |source: &str, dialect: &str| -> Vec<u64> {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter_map(|(line, _, code)| (code == "W210").then_some(line))
            .collect()
    };
    let in_proc = |body: &str| format!("proc p {{}} {{\n    set a(k) 1\n    {body}\n}}\np\n");
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (body, expected) in [
            ("if {[info exists a(k)]} { puts $a(j) }", &[3][..]),
            ("puts $a(j)", &[3]),
            ("puts $a(k)", &[]),
            ("array set a {j 1}; puts $a(j)", &[]),
            ("set n j; set a($n) 1; puts $a(j)", &[]),
            ("foo; puts $a(j)", &[]),
            ("if {[info exists a(j)]} { puts $a(j) }", &[]),
            ("lappend a(j) x; puts $a(j)", &[]),
            ("foreach a(j) {1} {}; puts $a(j)", &[]),
            ("puts \"[eval {set a(j) 1}] $a(j)\"", &[]),
            ("puts [list [uplevel 0 {set a(j) 1}] $a(j)]", &[]),
        ] {
            let source = in_proc(body);
            assert_eq!(
                w210_lines(&source, dialect),
                expected,
                "{dialect}: {source}"
            );
        }
        assert_eq!(
            w210_lines("set a(k) 1\nputs $a(j)\n", dialect),
            [2],
            "{dialect}: top level"
        );
        let linked = "proc p {} {\n    upvar 1 arr a\n    set a(k) 1\n    puts $a(j)\n}\n\
                      set arr(j) 1\np\n";
        assert_eq!(
            w210_lines(linked, dialect),
            [0_u64; 0],
            "{dialect}: {linked}"
        );
    }
    let default = "proc p {} {\n    array default set a 0\n    set a(k) 1\n    puts $a(j)\n}\np\n";
    assert_eq!(w210_lines(default, "tcl9.0"), [0_u64; 0], "{default}");
}

/// #2845 with #2879: an existence query under a computed key reads the array
/// as a whole and is no read before set, so a later read of a literal
/// element no write made draws W210 on that read alone. Pinned tclsh
/// 8.4-9.1 run `info exists a($k)` and raise `can't read "a(j)": no such
/// element in array` at the last line.
#[test]
fn diag_reads_an_element_no_write_made_after_a_computed_key_query() {
    let w210_lines = |source: &str, dialect: &str| -> Vec<u64> {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter_map(|(line, _, code)| (code == "W210").then_some(line))
            .collect()
    };
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (query, expected) in [
            ("info exists a($k)", &[4][..]),
            ("set e [info exists a($k)]", &[4]),
            ("if {[info exists a($k)]} {}", &[4]),
        ] {
            let source =
                format!("proc p {{k}} {{\n    set a(x) 1\n    {query}\n    puts $a(j)\n}}\np x\n");
            assert_eq!(
                w210_lines(&source, dialect),
                expected,
                "{dialect}: {source}"
            );
        }
    }
}

/// The reporter's follow-up in #2576: `ldset`'s `upvar` target is a loop
/// variable over the list it is handed, so the call may write any variable of
/// `infoErrorProc`, and W210 is silent for the whole procedure — at
/// `return $msg` as at a statement read. On 8.4 to 9.1 both calls run.
#[test]
fn diag_reads_no_return_after_a_computed_upvar_target() {
    let source = "proc ldset {varList to default} {\n    foreach var $varList {\n        \
                  upvar $var variable\n        set variable $default\n    }\n}\n\
                  proc infoErrorProc {body} {\n    ldset {opts msg} -to {}\n    \
                  foreach line [split $body \"\\n\"] {\n        \
                  lappend opts [string trim $line]\n    }\n    if {[llength $opts]} {\n        \
                  append msg \"some text\"\n    }\n    return $msg\n}\n\
                  puts [infoErrorProc \"a\\nb\"]\nputs [infoErrorProc {}]\n";
    let control = "proc p {c} {\n    if {$c} {\n        set msg x\n    }\n    return $msg\n}\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let w210 = |source: &str| {
            diagnostics_at(source, dialect, &[])
                .into_iter()
                .filter(|(_, _, code)| code == "W210")
                .map(|(line, column, _)| (line, column))
                .collect::<Vec<_>>()
        };
        assert_eq!(w210(source), [], "{dialect}");
        assert_eq!(w210(control), [(5, 12)], "{dialect}");
    }
}

/// A loop or `if` merge whose entry operand is a top-level name nothing has
/// set, reached only after code the module cannot see (#2335): the code may
/// have set the name, so a read of the merge draws no W210, as a read of the
/// name straight after the code draws none. On 8.4 to 9.1, with `foo` a
/// `proc foo {} { set ::g 7 }` the file does not hold, the loop prints 7 then
/// 1 and the `if` prints 7; without that `foo`, each control below raises
/// `can't read "g"` where it is reported.
#[test]
fn diag_reads_a_merge_after_code_the_module_cannot_see() {
    let body = "while {1} {\n    puts $g\n    if {$g == 1} break\n    set g 1\n}\n";
    let w210 = |source: &str, dialect: &str| {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, column, _)| (line, column))
            .collect::<Vec<_>>()
    };
    for dialect in ["tcl8.6", "tcl9.0"] {
        for source in [
            format!("foo\n{body}"),
            "foo\nforeach i {1 2} {\n    puts $g\n    set g $i\n}\n".to_owned(),
            "foo\nif {[llength $argv]} { set g 1 }\nputs $g\n".to_owned(),
        ] {
            assert_eq!(w210(&source, dialect), [], "{dialect}: {source}");
        }
        for (source, line) in [
            (body.to_owned(), 2),
            (
                "while {1} {\n    puts $g\n    foo\n    if {$g == 1} break\n    set g 1\n}\n"
                    .to_owned(),
                2,
            ),
            (format!("foo\nunset -nocomplain g\n{body}"), 4),
            (format!("if {{[llength $argv]}} foo\n{body}"), 3),
            (
                "foo\nif {[llength $argv]} { unset g }\nputs $g\n".to_owned(),
                3,
            ),
        ] {
            assert_eq!(
                w210(&source, dialect).first().map(|&(at, _)| at),
                Some(line),
                "{dialect}: {source}"
            );
        }
    }
}

/// A `for` proven true at entry runs at least once, whatever its test
/// after the step decides: a body that moves the counter past its bound
/// runs once (no W240, no W242), and only the loop false at entry is W240.
#[test]
fn diag_reads_the_entry_test_of_a_rotated_for() {
    let source = r"for {set i 0} {$i < 3} {incr i} {set i 5}
puts $i
for {set j 3} {$j < 3} {incr j} {error unexpected}
puts $j
for {set a 0} {$a < 3} {incr a} {set a 100}
for {set b 0} {$b < 3} {incr b} {incr b 50}
for {set c 0} {$c < 3} {incr c} {set d [incr c 5]}
for {set e 0} {$e < 3} {incr e} {foreach e {100} {}}
proc q {} { uplevel 1 {set f 100} }
for {set f 0} {$f < 3} {incr f} {q}
puts [list $a $b $c $d $e $f]
proc maybe_break {stop} {
    for {set count 0} {$count < 3} {incr count} {
        if {$stop} break
        set count 5
    }
    return $count
}
proc maybe_continue {skip} {
    for {set count 0} {$count < 3} {incr count} {
        set count 5
        if {$skip} continue
    }
    return $count
}
puts [list [maybe_break 0] [maybe_break 1] [maybe_continue 0] [maybe_continue 1]]
";
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, source),
            Some((true, "6\n3\n101 51 6 5 101 101\n6 0 6 6\n".to_owned())),
            "tclsh{series}"
        );
    }
    for series in RELEASES {
        let found = diagnostics_at(source, &format!("tcl{series}"), &["W242"]);
        let loops: Vec<_> = found
            .iter()
            .filter(|(_, _, code)| matches!(code.as_str(), "W240" | "W241" | "W242"))
            .map(|(line, column, code)| (*line, *column, code.as_str()))
            .collect();
        assert_eq!(loops, [(3, 15, "W240")], "tcl{series}: {found:?}");
    }
}

/// A loop bound `$n` or step `$s` that nothing in the loop writes is read
/// as the integer the unit proves it holds where the loop starts, as a
/// literal is: each counter here moves away from its bound, so the loop
/// never ends. A guard stops each pass after 1000 under tclsh.
#[test]
fn diag_reads_a_proven_loop_bound_and_step() {
    let source = r"proc p {} { set i 0; while {$i < 10} {incr i -1} }
proc q {} { set i 0; set n 10; while {$i < $n} {incr i -1} }
proc r {} { set i 0; set s -1; while {$i < 10} {incr i $s} }
proc t {} { set n 10; set s -1; for {set i 0} {$n > $i} {incr i $s} {} }
proc u {n} { set i 0; while {$i < $n} {incr i -1} }
";
    for series in RELEASES {
        let found = diagnostics_at(source, &format!("tcl{series}"), &["W242"]);
        let loops: Vec<_> = found
            .iter()
            .filter(|(_, _, code)| matches!(code.as_str(), "W240" | "W241" | "W242"))
            .map(|(line, _, code)| (*line, code.as_str()))
            .collect();
        assert_eq!(
            loops,
            [(1, "W241"), (2, "W241"), (3, "W241"), (4, "W241")],
            "tcl{series}: {found:?}"
        );
    }
    let guarded = r"proc q {} { set i 0; set n 10; while {$i < $n} {incr i -1; if {$i < -1000} {return away}} }
proc r {} { set i 0; set s -1; while {$i < 10} {incr i $s; if {$i < -1000} {return away}} }
puts [list [q] [r]]
";
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, guarded),
            Some((true, "away away\n".to_owned())),
            "tclsh{series}"
        );
    }
}

/// `tcl opt --profile full` over `source` under `series`' dialect: the
/// rewritten program, with the report the verb appends as comments.
fn opt_under(source: &str, series: &str) -> String {
    run_tcl(&[
        "opt",
        "--source",
        source,
        "--profile",
        "full",
        "--dialect",
        &format!("tcl{series}"),
    ])
}

/// `opt`'s program without its trailing report.
fn statements_of(optimised: &str) -> String {
    optimised
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `tcl opt` keeps a store that a write trace a sourced file added may
/// observe: the file runs in the procedure's frame (#2142). With a
/// `trace.tcl` that traces `f`, tclsh 8.6.18 and 9.0.5 print `0`, `1` and
/// `boom`; deleting both stores left only `boom`. A store overwritten before
/// the file is sourced is still removed.
#[test]
fn opt_keeps_a_store_a_sourced_trace_observes() {
    let traced = "proc p {} {\n    source trace.tcl\n    set f 0\n    \
                  try {error boom} finally {set f 1}\n}\ncatch {p} m\nputs $m\n";
    let before = "proc p {} {\n    set f 0\n    set f 1\n    source trace.tcl\n}\np\n";
    for series in ["8.6", "9.0"] {
        let program = statements_of(&opt_under(traced, series));
        assert!(
            program.contains("set f 0") && program.contains("set f 1"),
            "{series}: {program}"
        );
        let program = statements_of(&opt_under(before, series));
        assert!(
            !program.contains("set f 0") && program.contains("set f 1"),
            "{series}: {program}"
        );
    }
}

/// `tcl opt` keeps a store that a write trace a command the file cannot see
/// added may observe: such a command reaches the procedure's frame through
/// `uplevel 1` (#2881). With `foo` defined in another file as `uplevel 1
/// {trace add variable f write tr}`, tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and
/// 9.1.0 print `trace 0` and `trace 1` for each procedure, where the
/// rewritten ones printed nothing: O109 and O126 removed both stores. A
/// computed head and a command a substitution runs are such commands too. A
/// store the command runs after is still removed when it is overwritten.
#[test]
fn opt_keeps_a_store_an_unseen_commands_trace_observes() {
    const ELSEWHERE: &str = "proc tr {n1 n2 op} {upvar 1 $n1 v; puts \"trace $v\"}\n\
                             proc foo {} {uplevel 1 {trace add variable f write tr}}\n";
    let traced = [
        ("proc p {} {foo; set f 0; set f 1}\n", "p"),
        ("proc p {} {foo; set f 0; set f 1; return $f}\n", "p"),
        ("proc p {c} {$c; set f 0; set f 1}\n", "p foo"),
        (
            "proc p {} {set x [foo]; set f 0; set f 1; return $x}\n",
            "p",
        ),
    ];
    let before = "proc p {} {set f 0; set f 1; foo}\n";
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, call) in traced {
            let optimised = statements_of(&opt_under(source, series));
            assert_eq!(
                run_tclsh(&tclsh, &format!("{ELSEWHERE}{optimised}\n{call}\n"))
                    .map(|(ok, out)| (ok, out.lines().take(2).collect::<Vec<_>>().join("\n"))),
                Some((true, "trace 0\ntrace 1".to_owned())),
                "tclsh{series}:\n{optimised}"
            );
        }
        let program = statements_of(&opt_under(before, series));
        assert!(
            !program.contains("set f 0") && program.contains("set f 1"),
            "{series}: {program}"
        );
    }
}

/// O122 turns a procedure into a loop only when every self-call is a tail
/// call, wherever a non-tail one sits in its bracket script, and the loop
/// keeps the body's bytes: a line break inside a braced or quoted word is
/// part of its value (#2118).
#[test]
fn opt_loops_only_a_tail_recursive_body_and_keeps_its_literals() {
    let non_tail = [
        "proc walk {n acc} {\n  if {$n <= 0} { return $acc }\n  set acc [expr {$acc + [\nwalk [expr {$n - 2}] 0]}]\n  return [walk [expr {$n - 1}] $acc]\n}\nputs [walk 6 0]\nputs [walk 4 1]\n",
        "proc walk {n acc} {\n  if {$n <= 0} { return $acc }\n  set acc [expr {$acc + [set y 0; walk [expr {$n - 2}] 0]}]\n  return [walk [expr {$n - 1}] $acc]\n}\nputs [walk 6 0]\n",
        "proc f {n} {append marker .; if {$n <= 0} {return $marker}; set ignored \"{[f 0]}\"; return [f [expr {$n - 1}]]}\nputs [f 2]\n",
        "proc f {n} {append marker .; if {$n <= 0} {return $marker}; set ignored [if {$n > 0} {list [f 0]}]; return [f [expr {$n - 1}]]}\nputs [f 2]\n",
    ];
    let looped = [
        "proc build {n acc} {\n  if {$n <= 0} { return $acc }\n  return [build [expr {$n - 1}] \"$acc{first\nsecond}\"]\n}\nputs [build 2 x]\n",
        "proc count {n acc} {\n  if {$n <= 0} { return $acc }\n  set note {line one\nline two}\n  return [count [expr {$n - 1}] [string length $note]]\n}\nputs [count 3 0]\n",
    ];
    for (series, tclsh) in tclshs_from("8.5") {
        for source in non_tail {
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            assert!(
                !optimised.contains("while {1}"),
                "tcl{series}:\n{optimised}"
            );
        }
        for source in looped {
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            assert!(optimised.contains("while {1}"), "tcl{series}:\n{optimised}");
        }
    }
}

/// The ordered evaluation state's exit evidence: `tcl explore --show sccp`
/// over the expression that reads `x`, increments it and reads it again
/// prints the expression's value, 5, as `r#1` and the last write the
/// expression made, 2, as `x#2`.
#[test]
fn explore_sccp_prints_the_ordered_state() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set x 1; set r [expr {$x + [incr x] + $x}]; return $x}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(text.contains("r#1 = const(5)"), "{text}");
    assert!(text.contains("x#2 = const(2)"), "{text}");
}

/// The completion paths' exit evidence: `tcl explore --show sccp` over a
/// procedure that keeps the code of a `catch` in a substitution prints the
/// code, 1, as `c#1` and the message the script raised, `boom`, as `m#1`, and
/// the route the command was run on, `catch-protected`, answering `evaluated`.
#[test]
fn explore_sccp_prints_what_a_catch_completed_with() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set c [catch {error boom} m]; return $c}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(text.contains("c#1 = const(1)"), "{text}");
    assert!(text.contains("m#1 = const('boom')"), "{text}");
    assert!(
        text.contains("route catch: direct catch-protected (registry)"),
        "{text}"
    );
    assert!(text.contains("· answer: evaluated"), "{text}");
}

/// `tcl opt` over programs whose `catch` stands in a substitution forwards
/// what the script completed with and keeps what it wrote: the code and the
/// message, the value a body's `incr` left, and the condition #2231 reads
/// after one, each printing under tclsh 8.4 to 9.1 what the original prints.
#[test]
fn opt_forwards_what_a_nested_catch_completed_with() {
    let programs = [
        (
            "proc p {} {\n    set c [catch {error boom} m]\n    puts \"$c|$m\"\n}\np\n",
            "1|boom\n",
            "puts \"1|boom\"",
        ),
        (
            "set x 1\nset c [catch {incr x} m]\nputs \"$c|$m\"\nputs $x\n",
            "0|2\n2\n",
            "puts \"0|2\"\nputs 2",
        ),
        (
            "set x 1\nset c [catch {incr x}]\nif {$x == 2} {puts two} else {puts other}\n",
            "two\n",
            "puts two",
        ),
    ];
    for (source, printed, forwarded) in programs {
        for (series, tclsh) in tclshs_from("8.4") {
            let optimised = opt_under(source, series);
            let statements = statements_of(&optimised);
            assert!(statements.contains(forwarded), "tcl{series}:\n{optimised}");
            for program in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, printed.to_owned())),
                    "tclsh{series}:\n{program}"
                );
            }
        }
    }
}

/// A `catch` the flow graph lowers into a procedure's blocks — straight-line
/// statements — ends at a statement with no words of its own, and the solver
/// evaluates the `catch` as it does the one the graph keeps whole:
/// `tcl explore --show sccp` over `catch {set v 1} r` prints `r#1` as the 1 its
/// script returned, and over `set x 1; catch {incr x} m` prints `m#1` as 2 and
/// `x#2` as 2, where the state after the script would give 3.
#[test]
fn explore_sccp_prints_what_a_flattened_catch_returned() {
    let result = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {catch {set v 1} r; return $r}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(result.contains("r#1 = const(1)"), "{result}");
    assert!(
        result.contains("route catch: direct catch-protected (registry)"),
        "{result}"
    );
    assert!(result.contains("· answer: evaluated"), "{result}");

    let before = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set x 1; catch {incr x} m; return $m}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(before.contains("m#1 = const(2)"), "{before}");
    assert!(before.contains("x#2 = const(2)"), "{before}");
}

/// The value a flattened `catch` script ends with is the result variable's, so
/// the store it ends with is not one nothing reads: `tcl opt` keeps `set v $c`
/// where the result is a parameter's, and a global, and prints under tclsh 8.4
/// to 9.1 what the original prints.
#[test]
fn opt_keeps_the_store_a_flattened_catch_returns() {
    let programs = [
        (
            "proc p {c} {\n    catch {set v $c} m\n    puts \"<$m>\"\n}\np 7\n",
            "<7>\n",
            "set v ",
        ),
        (
            "set g 0\nproc p {c} {\n    global g\n    catch {set v $c} g\n}\np 7\nputs $g\n",
            "7\n",
            "set v ",
        ),
    ];
    for (source, printed, kept) in programs {
        for (series, tclsh) in tclshs_from("8.4") {
            let optimised = opt_under(source, series);
            assert!(
                statements_of(&optimised).contains(kept),
                "tcl{series}:\n{optimised}"
            );
            for program in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, printed.to_owned())),
                    "tclsh{series}:\n{program}"
                );
            }
        }
    }
}

/// The interface page's seven ordered-state programs through `tcl opt`,
/// each printing under tclsh 8.4 to 9.1 what the original prints: the value
/// of the expression and what `x` holds after it, 5 and 2, 0 and 1, 21 and
/// 10, 5 and 3, 2 and 2, 3 and 2, and — for an error between a write and the
/// end of the expression inside a `catch` — the message and 2. Both reads
/// after the expression are the proved values, and the error path's is not.
#[test]
fn opt_prints_what_tclsh_prints_for_the_seven_ordered_state_programs() {
    let expressions = [
        ("{$x + [incr x] + $x}", "5", "2"),
        ("{0 && [incr x]}", "0", "1"),
        ("{$x + [set x 10] + $x}", "21", "10"),
        ("{[incr x] + [incr x]}", "5", "3"),
        ("{$x ? [incr x] : [incr x 10]}", "2", "2"),
        ("\"$x + [incr x]\"", "3", "2"),
    ];
    let mut programs: Vec<(String, String, bool)> = expressions
        .iter()
        .map(|(expression, value, after)| {
            (
                format!("set x 1\nset r [expr {expression}]\nputs $r\nputs $x\n"),
                format!("{value}\n{after}\n"),
                true,
            )
        })
        .collect();
    programs.push((
        "set x 1\ncatch {expr {[incr x] + [error mid]}} msg\nputs $msg\nputs $x\n".to_owned(),
        "mid\n2\n".to_owned(),
        false,
    ));
    for (source, printed, forwarded) in &programs {
        for (series, tclsh) in tclshs_from("8.4") {
            let optimised = opt_under(source, series);
            let statements = statements_of(&optimised);
            let (value, after) = printed.split_once('\n').expect("two lines");
            if *forwarded {
                assert!(
                    statements.contains(&format!("puts {value}\nputs {after}")),
                    "tcl{series}:\n{optimised}"
                );
            } else {
                assert!(
                    statements.contains("set x 1") && statements.contains("puts $x"),
                    "tcl{series}: no earlier x is forwarded\n{optimised}"
                );
            }
            for program in [source.as_str(), optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, printed.clone())),
                    "tclsh{series}:\n{program}"
                );
            }
        }
    }
}

/// The absent-cell table's `unset` line through `tcl explore --show sccp`:
/// `unset p nosuch q` unbinds `p`, raises on the absent name and leaves `q`,
/// so the route answers an error after one store, and that store is the
/// unbinding of `p`.
#[test]
fn explore_sccp_prints_what_an_unset_stores_before_its_error() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set p 1; set q 2; unset p nosuch q}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(
        text.contains("route unset: direct variable-unset (registry)"),
        "{text}"
    );
    assert!(
        text.contains("· answer: evaluated: error after 1 store"),
        "{text}"
    );
    assert!(
        text.contains("· path error after 1 store: unbind p"),
        "{text}"
    );
}

/// The ordered-state witness whose expression raises after a write, in a
/// procedure, where the `catch` is lowered into blocks: `tcl explore --show
/// sccp` proves `x` 2 on the error path — the expression's route answers an
/// error after one store, the write of 2 — and so `x` after the `catch`.
#[test]
fn explore_sccp_prints_x_exact_on_the_error_path() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set x 1; catch {expr {[incr x] + [error mid]}} msg; return $x}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(text.contains("route expr: expression tcl.expr"), "{text}");
    assert!(
        text.contains("· answer: evaluated: error after 1 store"),
        "{text}"
    );
    assert!(
        text.contains("· path error after 1 store: write x = 2"),
        "{text}"
    );
    assert!(text.contains("x#3 = const(2)"), "{text}");
    assert!(text.contains("msg#1 = const('mid')"), "{text}");
}

/// The programs of the design page's prefix rule through the shipped binary,
/// each in a procedure: a command that raises part-way leaves the stores
/// before its failure and nothing after — save `scan`, which goes on past
/// the array — and `tcl opt` keeps what each program prints under every
/// release from the first that has its command.
#[test]
fn opt_prints_what_tclsh_prints_for_the_prefix_programs() {
    let programs: [(&str, &str, &str, &str, &str); 10] = [
        (
            "set a old\n    array set b {k keep}",
            "lassign {new second} a b",
            "puts \"$a $b(k)\"",
            "new keep\n",
            "8.5",
        ),
        (
            "array set b {k keep}\n    set a old\n    set c old",
            "lassign {x y z} a b c",
            "puts \"$a $c\"",
            "x old\n",
            "8.5",
        ),
        (
            "array set b {k keep}\n    set a old",
            "foreach {a b} {new second} {set inside 1}",
            "puts \"$a [info exists inside]\"",
            "new 0\n",
            "8.4",
        ),
        (
            "array set b {k keep}\n    set a old",
            "scan {1 2} {%d %d} a b",
            "puts $a",
            "1\n",
            "8.4",
        ),
        (
            "array set a {k keep}\n    set b old",
            "scan {1 2} {%d %d} a b",
            "puts \"$a(k) $b\"",
            "keep 2\n",
            "8.4",
        ),
        (
            "array set b {k keep}\n    set a old",
            "regexp {(x)(y)} xy a b",
            "puts $a",
            "xy\n",
            "8.4",
        ),
        (
            "set p 1\n    set q 2",
            "unset p nosuch q",
            "puts \"[info exists p] $q\"",
            "0 2\n",
            "8.4",
        ),
        (
            "set x 1",
            "append x 2 [error boom]",
            "puts $x",
            "1\n",
            "8.4",
        ),
        (
            "set w 0",
            "set r [expr {1 + [error mid]}]",
            "puts [info exists r]",
            "0\n",
            "8.4",
        ),
        (
            "set x 1",
            "expr {[incr x] + [error mid]}",
            "puts $x",
            "2\n",
            "8.4",
        ),
    ];
    for (before, body, after, printed, first) in programs {
        let source =
            format!("proc p {{}} {{\n    {before}\n    catch {{{body}}} m\n    {after}\n}}\np\n");
        for (series, tclsh) in tclshs_from(first) {
            let optimised = opt_under(&source, series);
            for program in [source.as_str(), optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, printed.to_owned())),
                    "tclsh{series}:\n{program}"
                );
            }
        }
    }
}

/// #2141's programs through the shipped binary: a write nested in a braced
/// `expr` word is a write of the frame, so `tcl opt` forwards nothing past it
/// to the `puts $x` that follows a `puts` argument — `5` then `2` where it
/// printed `5` then `1` — and keeps the stores the expression reads, so the
/// optimised program neither raises `can't read "n"` nor answers 3 for
/// `[incr n] + [incr n]`; `tcl diag` calls neither store unused.
#[test]
fn opt_keeps_what_the_issue_2141_programs_read() {
    let programs = [
        (
            "set x 1\nputs [expr {$x + [incr x] + $x}]\nputs $x\n",
            "5\n2\n",
            "puts $x",
        ),
        (
            "set x 1\nputs [expr {$x + [set x 10] + $x}]\nputs $x\n",
            "21\n10\n",
            "puts $x",
        ),
        (
            "proc p {} {\n    set n 1\n    set r [expr {$n + [incr n]}]\n    return $r\n}\nputs [p]\n",
            "3\n",
            "set n 1",
        ),
        (
            "proc q {} {\n    set n 1\n    set r [expr {[incr n] + [incr n]}]\n    return $r\n}\nputs [q]\n",
            "5\n",
            "set n 1",
        ),
    ];
    for (source, printed, kept) in programs {
        for (series, tclsh) in tclshs_from("8.4") {
            let optimised = opt_under(source, series);
            assert!(
                statements_of(&optimised).contains(kept),
                "tcl{series}:\n{optimised}"
            );
            for program in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, printed.to_owned())),
                    "tclsh{series}:\n{program}"
                );
            }
        }
        let found = diagnostics_at(source, "tcl8.6", &[]);
        assert!(
            !found.iter().any(|(_, _, code)| code == "W211"),
            "no store is unused: {found:?}\n{source}"
        );
    }
}

/// The nested equality program: inside `if {$x eq "a"}`'s arm `x` is `a`, so
/// `if {$x eq "b"}` there never holds. The procedure's argument is a global
/// no call site pins, so the outer test is the only evidence.
const NESTED_EQUALITY: &str = "proc p {x} {\n    if {$x eq \"a\"} {\n        if {$x eq \"b\"} {puts never} else {puts inner}\n    }\n}\nset ::v a\np $::v\nset ::v b\np $::v\n";

/// The nested equality decides through the shipped binary under every
/// release: `tcl diag` reports I230 on the inner condition (line 3), `tcl
/// opt --profile full` drops `puts never`, and both programs print `inner`
/// under every tclsh release on the oracle's path.
#[test]
fn the_nested_equality_decides_through_diag_and_opt() {
    for series in RELEASES {
        let dialect = format!("tcl{series}");
        let found = diagnostics_at(NESTED_EQUALITY, &dialect, &[]);
        assert!(
            found
                .iter()
                .any(|(line, _, code)| *line == 3 && code == "I230"),
            "{dialect}: {found:?}"
        );
        let optimised = statements_of(&opt_under(NESTED_EQUALITY, series));
        assert!(!optimised.contains("puts never"), "{dialect}:\n{optimised}");
    }
    for (series, tclsh) in tclshs_from("8.4") {
        let optimised = statements_of(&opt_under(NESTED_EQUALITY, series));
        for program in [NESTED_EQUALITY, optimised.as_str()] {
            assert_eq!(
                run_tclsh(&tclsh, program),
                Some((true, "inner\n".to_owned())),
                "tclsh{series}:\n{program}"
            );
        }
    }
}

/// The eleven loop programs of the interface page (§ *Bounded-loop
/// enumeration*) through the shipped binary: each loop runs to its exit over
/// exact state, so `tcl diag` reports I230 on the branch after it (line 2) and
/// `tcl opt --profile full` keeps only the arm that runs, under every release
/// the analysis names; the original and the optimised program print the same
/// under every tclsh release on the oracle's path.
#[test]
fn the_eleven_loop_witnesses() {
    let witnesses = [
        ("for {set i 0} {$i < 5} {incr i} {}", "$i == 5", true),
        (
            "set t 0; for {set i 0} {$i < 4} {incr i} {incr t $i}",
            "$t == 6",
            true,
        ),
        (
            "for {set i 0} {$i < 10} {incr i} {if {$i == 3} break}",
            "$i == 3",
            true,
        ),
        (
            "set t 0; for {set i 0} {$i < 4} {incr i} {if {$i == 1} continue; incr t}",
            "$t == 3",
            true,
        ),
        ("for {set i 0} {$i < 2.5} {incr i} {}", "$i == 3", true),
        ("set i 0; for {} {$i < 3} {} {incr i 2}", "$i == 4", true),
        (
            "set n 0; for {set i 0} {$i < 3} {incr i} {set i [expr {$i + 1}]; incr n}",
            "$i == 4 && $n == 2",
            true,
        ),
        (
            "catch {for {set i 0} {$i < 5} {incr i} {if {$i == 2} {error x}}}",
            "$i == 2",
            true,
        ),
        ("foreach x {} {}", "[info exists x]", false),
        ("foreach {a b} {1 2 3} {}", "$a == 3 && $b eq \"\"", true),
        (
            "set n 0; foreach x {1 2 3} {if {$x == 2} break; incr n}",
            "$n == 1 && $x == 2",
            true,
        ),
    ];
    let tclshs = tclshs_from("8.4");
    for (program, condition, holds) in witnesses {
        let source = format!("{program}\nif {{{condition}}} {{puts yes}} else {{puts no}}\n");
        let (printed, dropped) = if holds { ("yes", "no") } else { ("no", "yes") };
        for series in RELEASES {
            let dialect = format!("tcl{series}");
            let found = diagnostics_at(&source, &dialect, &[]);
            assert!(
                found
                    .iter()
                    .any(|(line, _, code)| *line == 2 && code == "I230"),
                "{dialect}: {source}{found:?}"
            );
            let optimised = statements_of(&opt_under(&source, series));
            assert!(
                !optimised.contains(&format!("puts {dropped}")),
                "{dialect}: {source}{optimised}"
            );
            for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
                for text in [source.as_str(), optimised.as_str()] {
                    assert_eq!(
                        run_tclsh(tclsh, text),
                        Some((true, format!("{printed}\n"))),
                        "tclsh{series}:\n{text}"
                    );
                }
            }
        }
    }
}

/// A `for` proven to run once has its condition tested again after the
/// step (the lowering rotates it); the false decision there is no decision
/// about the word the entry test shares, so `opt` keeps `{$i < 1}`. A
/// decision that agrees with entry still folds, and a loop false at entry
/// is still removed.
#[test]
fn opt_keeps_the_condition_of_a_for_that_runs_once() {
    let once = [
        "for {set i 0} {$i < 1} {incr i} { set r q }\nputs $r\n",
        "proc p {} {for {set i 0} {$i < 1} {incr i} {set r q}; return $r}\nset command p\nputs [$command]\n",
        "for {set i 0} {$i < 3} {incr i} {set i 5}\nputs $i\n",
    ];
    let always = "set n 0\nfor {set i 0} {$i < 1} {} {incr n; if {$n > 2} break}\nputs $n\n";
    let never = "for {set i 0} {$i < 0} {incr i} {puts never}; puts done\n";
    let tclshs = tclshs_from("8.4");
    for series in RELEASES {
        let mut rewrites = Vec::new();
        for source in once {
            let optimised = statements_of(&opt_under(source, series));
            assert!(
                !optimised.contains("{0}") && optimised.contains("$i <"),
                "tcl{series}:\n{optimised}"
            );
            rewrites.push((source, optimised));
        }
        let optimised = statements_of(&opt_under(always, series));
        assert!(
            optimised.contains("{set i 0} {1} {}"),
            "tcl{series}:\n{optimised}"
        );
        rewrites.push((always, optimised));
        let optimised = statements_of(&opt_under(never, series));
        assert!(
            !optimised.contains("puts never") && optimised.contains("puts done"),
            "tcl{series}:\n{optimised}"
        );
        rewrites.push((never, optimised));
        for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
            for (source, optimised) in &rewrites {
                assert_eq!(
                    run_tclsh(tclsh, source),
                    run_tclsh(tclsh, optimised),
                    "tclsh{series}:\n{source}\n---\n{optimised}"
                );
            }
        }
    }
}

#[test]
fn opt_preserves_command_substitution_boundaries_in_interpolation() {
    use tcl_test_support::witness_tclsh;

    let cases = [
        ("puts \"x[string length {a]b}]y\"\n", Some("x3y\n")),
        (
            r#"puts "q[string length "a]b"]r"
puts "u[string length {a[b}]v"
puts "e[string length a\]b]f"
puts "m[string length {a]b}]/[string length "a]b"]n"
puts [string match -nocase {a]€} {€a}]
puts [string length {a]€}]
puts [string length abc]
puts {z[string length abc]w}
"#,
            Some("q3r\nu3v\ne3f\nm3/3n\n0\n3\n3\nz[string length abc]w\n"),
        ),
        (
            "set {x[string length abc]} [info patchlevel]\nputs \"v=${x[string length abc]}\"\n",
            None,
        ),
        (
            "set {x[string length abc]} marker\nputs \"[expr {${x[string length abc]} eq {marker}}]:[string length abc]\"\n",
            Some("1:3\n"),
        ),
        (
            "puts \"x[string length abc]a[\n\\\n# ] comment\nset y \"b\"\n]c\"\n",
            Some("x3abc\n"),
        ),
        (
            "puts pre[string length {a]b}]post\nputs [string length abc][string length xyz]\nputs x[string length abc]\n",
            Some("pre3post\n33\nx3\n"),
        ),
        (
            "set x 1\nputs \"[string range {a]} $x 1]\"\nputs \"p[string range {a]} $x 1]q$x\"\n",
            Some("]\np]q1\n"),
        ),
        ("puts a\"x[string length abc]y\n", Some("a\"x3y\n")),
        ("puts a[string length abc]\\", Some("a3\\\n")),
        ("puts \"$[string length abc]\"\n", Some("$3\n")),
        ("puts \"$:[string toupper :bar]\"\n", Some("$::BAR\n")),
        ("puts \"\\x[string range abc 2 1]3\"\n", Some("x3\n")),
        (
            "proc p {x} {puts \"$x[string length abc]\"; puts \"$x[string range abc 2 1]3\"}; p A\n",
            Some("A3\nA3\n"),
        ),
    ];
    for series in RELEASES {
        let version = tcl_dialect::TclVersion::from_version_string(series).unwrap();
        let tclsh = witness_tclsh(version);
        for (index, (source, expected)) in cases.into_iter().enumerate() {
            let output = absent_config_home().with_extension("tcl");
            run_tcl(&[
                "opt",
                "--source",
                source,
                "--profile",
                "full",
                "--dialect",
                &format!("tcl{series}"),
                "--output",
                output.to_str().expect("UTF-8 output path"),
            ]);
            let rewritten = std::fs::read_to_string(&output).expect("read optimised script");
            std::fs::remove_file(output).expect("remove optimised script");
            if index == 0 {
                assert_eq!(rewritten.trim_end(), r#"puts "x3y""#, "tcl{series}");
            }
            let Some(tclsh) = &tclsh else { continue };
            let before = run_tclsh_file(&tclsh.path, source).expect("run original");
            let expected =
                expected.map_or_else(|| format!("v={}\n", tclsh.patchlevel), str::to_owned);
            assert!(before.success() && before.stderr.is_empty(), "{before:?}");
            assert_eq!(before.stdout, expected.as_bytes(), "tcl{series}: {source}");
            let after = run_tclsh_file(&tclsh.path, &rewritten).expect("run optimised");
            assert_eq!(after, before, "tcl{series}:\n{source}\n{rewritten}");
        }
    }
}

/// Through the shipped binary, `tcl opt --profile
/// full` folds `[p]` to `foo` — `p`'s return computed, the constant read
/// from its seedless lattice — and `tcl explore --show interproc` prints the
/// summary that answers it, foldable with the return shape `const('foo')`.
/// The original and the optimised program print `foo` under each release's
/// tclsh.
#[test]
fn o103_summary_path_folds_a_computed_return() {
    let source = "proc p {} {set x [string range foobar 0 2]; return $x}\nputs [p]\n";
    let tclshs = tclshs_from("8.4");
    for series in RELEASES {
        let optimised = statements_of(&opt_under(source, series));
        assert!(optimised.contains("puts foo"), "tcl{series}: {optimised}");
        for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
            for text in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(tclsh, text),
                    Some((true, "foo\n".to_owned())),
                    "tclsh{series}:\n{text}"
                );
            }
        }
    }
    let summary = run_tcl(&[
        "explore",
        "--source",
        source,
        "--show",
        "interproc",
        "--text",
        "--no-colour",
    ]);
    assert!(summary.contains("foldable: yes"), "{summary}");
    assert!(summary.contains("return shape: const('foo')"), "{summary}");
}

/// A procedure whose callee reads a namespace variable by substitution is
/// not pure, so O103 leaves `[main]`: the read fires the trace the script
/// installed (#2332). tclsh 8.5 to 9.1 print `traced` then `ok` for both the
/// original and the optimised program (8.4 has no `apply`).
#[test]
fn o103_keeps_a_call_whose_callee_reads_a_namespace_variable() {
    let source = "set ::seen 0\nproc x {} {return $::seen}\n\
        trace add variable ::seen read {apply {{args} {puts traced}}}\n\
        proc main {} {set u [x]; return ok}\nputs [main]\n";
    let tclshs = tclshs_from("8.5");
    for series in RELEASES.into_iter().filter(|series| *series >= "8.5") {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            optimised.contains("puts [main]"),
            "tcl{series}: {optimised}"
        );
        for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
            for text in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(tclsh, text),
                    Some((true, "traced\nok\n".to_owned())),
                    "tclsh{series}:\n{text}"
                );
            }
        }
    }
}

#[test]
fn explore_counts_namespace_substitutions_as_reads() {
    let source = r"
namespace eval ::ns {}
proc x {arg} {return $::seen}
proc qualified {arg} {return $::ns::v}
proc via_global {arg} {global seen; return $seen}
proc via_variable {arg} {variable seen; return $seen}
proc via_set {arg} {return [set ::seen]}
proc caller {arg} {return [x $arg]}
proc local {seen} {return $seen}
proc literal {arg} {return {$::seen}}
";
    let output = run_tcl(&[
        "explore",
        "--source",
        source,
        "--show",
        "interproc",
        "--json",
    ]);
    let result: serde_json::Value = serde_json::from_str(&output).expect("explorer JSON");
    let summaries = result["interprocedural"]
        .as_array()
        .expect("procedure summaries");
    for (name, pure) in [
        ("::x", false),
        ("::qualified", false),
        ("::via_global", false),
        ("::via_variable", false),
        ("::via_set", false),
        ("::caller", false),
        ("::local", true),
        ("::literal", true),
    ] {
        let summary = summaries
            .iter()
            .find(|row| row["name"] == name)
            .expect(name);
        assert_eq!(summary["pure"].as_bool(), Some(pure), "{summary}");
        assert_eq!(summary["writesGlobal"].as_bool(), Some(false), "{summary}");
    }
}

/// `tcl explore --show sccp` prints what `bump n` leaves in `::p`'s `n` as
/// `const(2)`, the call applying `bump`'s summary.
#[test]
fn explore_sccp_prints_what_a_call_leaves_in_its_name_argument() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc bump {name} {upvar 1 $name v; incr v}; proc p {} {set n 1; bump n; return $n}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    let p = text.split("function ::p").nth(1).expect("::p's section");
    assert!(p.contains("n#2 = const(2)"), "{text}");
}

/// Through the shipped binary, `tcl explore --show interproc` prints, among
/// a caller's globals, the global it writes through
/// a qualified or aliased `Name` argument — `bump ::g`, `upvar #0 g x; bump
/// x`, `global g; bump g` — and says a caller whose argument names a place
/// the summary cannot name has none.
#[test]
fn explore_interproc_prints_the_global_a_name_argument_writes() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc bump {name {by 1}} {upvar 1 $name v; incr v $by}\nset g 1\n\
         proc c {} {bump ::g; return $::g}\nproc d {} {upvar #0 g x; bump x}\n\
         proc e {} {global g; bump g}\n\
         proc f {c} {if {$c} {upvar #0 g x} else {upvar #0 k x}; bump x}\nputs [c]\n",
        "--show",
        "interproc",
        "--text",
        "--no-colour",
    ]);
    let transfer = |caller: &str| {
        text.split(&format!("{caller} arity"))
            .nth(1)
            .and_then(|section| section.lines().find(|line| line.contains("transfer:")))
            .unwrap_or_default()
            .to_owned()
    };
    for caller in ["::c", "::d", "::e"] {
        assert!(
            transfer(caller)
                .ends_with("transfer: globals: ::g binds a scalar · completes: ok or error"),
            "{caller}: {text}"
        );
    }
    assert!(
        transfer("::f").ends_with("transfer: none — a call is a barrier"),
        "{text}"
    );
}

/// The `bump` of the summary witnesses.
const BUMP: &str = "proc bump {name {by 1}} {upvar 1 $name v; incr v $by}\n";

/// The seven summary witnesses through the shipped binary (the compiler's
/// `the_seven_summary_witnesses`): under each release's dialect `tcl opt
/// --profile full` leaves the line each call proves or keeps, and the original
/// and the optimised program print alike under that release's tclsh, or stop
/// alike, with nothing printed, where 8.4's `incr` raises on an absent
/// variable.
#[test]
fn the_seven_summary_witnesses() {
    // The program, what it prints, the first release that prints it, and the
    // line `tcl opt` leaves from that release and before it.
    let witnesses = [
        (
            format!("{BUMP}set n 1\nbump n\nbump n 2\nputs $n\n"),
            "4\n",
            "8.4",
            "puts 4",
            "puts 4",
        ),
        (
            "proc reset {name} {upvar 1 $name v; unset v}\nset m 1\nreset m\n\
             if {[info exists m]} {puts bound} else {puts unbound}\n"
                .to_owned(),
            "unbound\n",
            "8.4",
            "if {0} {} else {puts unbound}",
            "if {0} {} else {puts unbound}",
        ),
        (
            format!(
                "{BUMP}proc twice {{name}} {{upvar 1 $name w; bump w; bump w}}\n\
                 set t 1\ntwice t\nputs $t\n"
            ),
            "3\n",
            "8.4",
            "puts 3",
            "puts 3",
        ),
        (
            "proc g {} {set ::counter 5}\ng\nputs $::counter\n".to_owned(),
            "5\n",
            "8.4",
            "puts $::counter",
            "puts $::counter",
        ),
        (
            "proc rec {n} {if {$n <= 0} {return 0}; expr {$n + [rec [expr {$n - 1}]]}}\n\
             puts [rec 4]\n"
                .to_owned(),
            "10\n",
            "8.4",
            "puts 10",
            "puts 10",
        ),
        (
            "proc ctr {} {incr ::hits}\nctr\nctr\nputs $::hits\n".to_owned(),
            "2\n",
            "8.5",
            "puts $::hits",
            "puts $::hits",
        ),
        (
            format!("{BUMP}bump absent\nputs $absent\n"),
            "1\n",
            "8.5",
            "puts 1",
            "puts $absent",
        ),
    ];
    let tclshs = tclshs_from("8.4");
    for (source, printed, first, line, line_before) in &witnesses {
        for series in RELEASES {
            let optimised = statements_of(&opt_under(source, series));
            let expected = if series >= *first { line } else { line_before };
            assert!(
                optimised.lines().any(|found| found == *expected),
                "tcl{series}: {expected}\n{optimised}"
            );
            let output = if series >= *first {
                Some((true, (*printed).to_owned()))
            } else {
                Some((false, String::new()))
            };
            for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
                for text in [source.as_str(), optimised.as_str()] {
                    assert_eq!(run_tclsh(tclsh, text), output, "tclsh{series}:\n{text}");
                }
            }
        }
    }
}

/// One summary serves both callers, and #2134's nested caller keeps the
/// callee whole, through the shipped binary: `tcl opt --profile full` leaves
/// `bump`'s `upvar 1 $name v` as written, and the original and the optimised
/// program print `2 11` and `2 11 11` under each release's tclsh.
#[test]
fn two_callers_share_one_summary() {
    let programs = [
        (
            "proc bump {name} {upvar 1 $name v; incr v}\nset n 1\nbump n\n\
             set other 10\nbump other\nputs \"$n $other\"\n",
            "2 11\n",
        ),
        (
            "proc bump {name} {\n  upvar 1 $name v\n  incr v\n}\nset n 1\nset m 10\n\
             bump n\nset z [bump m]\nputs \"$n $m $z\"\n",
            "2 11 11\n",
        ),
    ];
    let tclshs = tclshs_from("8.4");
    for (source, printed) in programs {
        for series in RELEASES {
            let optimised = statements_of(&opt_under(source, series));
            assert!(
                optimised.contains("upvar 1 $name v"),
                "tcl{series}: {optimised}"
            );
            for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
                for text in [source, optimised.as_str()] {
                    assert_eq!(
                        run_tclsh(tclsh, text),
                        Some((true, printed.to_owned())),
                        "tclsh{series}:\n{text}"
                    );
                }
            }
        }
    }
}

/// `tcl opt --profile full` over `source` under the Jim dialect.
fn opt_under_jim(source: &str) -> String {
    run_tcl(&[
        "opt",
        "--source",
        source,
        "--profile",
        "full",
        "--dialect",
        "jim",
    ])
}

/// Run `source` and its `opt` rewrite under the reference tclsh of each of
/// `releases`: both print `printed`.
fn both_print(source: &str, releases: &[&str], printed: &str) {
    let tclshs = tclshs_from("8.4");
    for (series, tclsh) in tclshs
        .iter()
        .filter(|(series, _)| releases.contains(series))
    {
        let optimised = statements_of(&opt_under(source, series));
        for program in [source, optimised.as_str()] {
            assert_eq!(
                run_tclsh(tclsh, program),
                Some((true, printed.to_owned())),
                "tclsh{series}:\n{program}"
            );
        }
    }
}

/// tclsh 8.5.19 to 9.1.0 print 2^64 as `1.844674407370955e+19`, which reads
/// back as 2^64 - 2048, so the folder writes no literal for it: `entier` of
/// the stored value is still 18446744073709551616, and the printed double is
/// still tclsh's own spelling.
#[test]
fn opt_writes_no_literal_for_a_double_whose_spelling_does_not_read_back() {
    let source = "set x [expr {2.0**64}]\nputs [expr {entier($x)}]\nputs [expr {2.0**64}]\n";
    for series in ["8.5", "8.6", "9.0", "9.1"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            !optimised.contains("e+19"),
            "tcl{series}: a lossy literal was written\n{optimised}"
        );
    }
    both_print(
        source,
        &["8.5", "8.6", "9.0", "9.1"],
        "18446744073709551616\n1.844674407370955e+19\n",
    );
}

/// Tcl 8.4 and Jim print a computed double with `%.12g`: the folder spells
/// one that reads back the way they do (`1e-05`) and writes none for one
/// that does not (`1.0/3` is `0.333333333333`, whose `string length` is 14
/// on 8.4, not the 18 of 8.5's spelling) — #2395.
#[test]
fn opt_spells_doubles_as_tcl_8_4_and_jim_do() {
    let source = "puts [expr {1e-5 * 1}]\nset y [expr {1.0/3}]\nputs $y\nputs [string length $y]\n";
    let tcl84 = statements_of(&opt_under(source, "8.4"));
    let jim = statements_of(&opt_under_jim(source));
    for (dialect, optimised) in [("tcl8.4", &tcl84), ("jim", &jim)] {
        assert!(
            !optimised.contains("0.3333333333333333") && !optimised.contains("puts 18"),
            "{dialect}: folded under 8.5's spelling\n{optimised}"
        );
        assert!(!optimised.contains("1e-5\n"), "{dialect}:\n{optimised}");
    }
    assert!(tcl84.contains("puts 1e-05"), "{tcl84}");
    both_print(source, &["8.4"], "1e-05\n0.333333333333\n14\n");
    let later = statements_of(&opt_under(source, "8.6"));
    assert!(later.contains("puts 1e-5"), "{later}");
}

/// A script that sets `tcl_precision` changes how 8.4 to 8.6 print a double
/// (9.0 removed the variable): the folder spells no computed double there,
/// and folds as before under 9.0 and 9.1.
#[test]
fn opt_spells_no_double_where_the_script_sets_tcl_precision() {
    let source = "set tcl_precision 6\nset a [expr {1.5 * 2}]\nputs $a\nputs [expr {1.0/3}]\n";
    for series in ["8.4", "8.5", "8.6"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            !optimised.contains("puts 3.0") && !optimised.contains("0.3333"),
            "tcl{series}: a double folded under a script-set precision\n{optimised}"
        );
    }
    for series in ["9.0", "9.1"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(optimised.contains("puts 3.0"), "tcl{series}:\n{optimised}");
    }
    for (series, tclsh) in tclshs_from("8.4") {
        let optimised = statements_of(&opt_under(source, series));
        assert_eq!(
            run_tclsh(&tclsh, source),
            run_tclsh(&tclsh, &optimised),
            "tclsh{series}:\n{optimised}"
        );
    }
    // A name the program computes may be `tcl_precision` too.
    let computed = "set v tcl_\nappend v precision\nset $v 6\nputs [expr {1.5 * 2}]\n";
    let optimised = statements_of(&opt_under(computed, "8.6"));
    assert!(!optimised.contains("puts 3.0"), "{optimised}");
}

/// tclsh 8.4.20 and 8.5.19 print a computed `INT64_MIN` as `-8`
/// (`TclFormatInt`), so the folder leaves the computation for the program's
/// own runtime there; 8.6 onward print the digits, which the folder writes.
#[test]
fn opt_writes_no_literal_for_int64_min_where_the_release_prints_minus_eight() {
    let source = "puts [expr {-9223372036854775807 - 1}]\n\
                  puts [string length [expr {~9223372036854775807}]]\n\
                  proc h {} {return [expr {int(-9223372036854775808.0)}]}\nputs [h]\n";
    for series in ["8.4", "8.5"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            !optimised.contains("9223372036854775808\n") && !optimised.contains("puts 20"),
            "tcl{series}: folded the digits\n{optimised}"
        );
    }
    for series in ["8.6", "9.0", "9.1"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            optimised.contains("puts -9223372036854775808"),
            "tcl{series}:\n{optimised}"
        );
    }
    for (series, tclsh) in tclshs_from("8.4") {
        let printed = if series < "8.6" {
            "-8\n2\n-8\n"
        } else {
            "-9223372036854775808\n20\n-9223372036854775808\n"
        };
        let optimised = statements_of(&opt_under(source, series));
        for program in [source, optimised.as_str()] {
            assert_eq!(
                run_tclsh(&tclsh, program),
                Some((true, printed.to_owned())),
                "tclsh{series}:\n{program}"
            );
        }
    }
}

/// The one-word `set y` reads `y`, so the store feeding it is live (#2264):
/// `proc p {} { set y 5; set y }` returns 5 under tclsh 8.4 to 9.1, and `tcl
/// opt` keeps `set y 5` rather than leaving a getter that raises. `tcl diag`
/// draws no W211 on that store, and W210 on a getter nothing set.
#[test]
fn opt_keeps_the_store_a_one_word_set_reads() {
    let programs = [
        ("proc p {} { set y 5; set y }\nputs [p]\n", "5\n"),
        (
            "proc p {} { set y 5; set y; return ok }\nputs [p]\n",
            "ok\n",
        ),
        ("proc p {} { set {$x} 5; set {$x} }\nputs [p]\n", "5\n"),
        ("proc p {} { set y 5; ::set y }\nputs [p]\n", "5\n"),
        ("proc p {} { set y 5; if {1} { set y } }\nputs [p]\n", "5\n"),
        ("proc p {} { set y 5; incr y }\nputs [p]\n", "6\n"),
        ("proc p {n} { set y 5; set $n }\nputs [p y]\n", "5\n"),
        // A computed key of a bareword array reads the array, so every
        // element store stays live (S14).
        ("proc p {k} { set a(x) 1; set a($k) }\nputs [p x]\n", "1\n"),
        (
            "proc p {k} { set a(x) 1; set a([string trim $k]) }\nputs [p x]\n",
            "1\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, printed) in programs {
            assert_eq!(
                run_tclsh(&tclsh, source),
                Some((true, printed.to_owned())),
                "tclsh{series}:\n{source}"
            );
            rewrite_behaves_alike(source, series, &tclsh);
        }
        let dialect = format!("tcl{series}");
        let found = diagnostics_at(programs[0].0, &dialect, &[]);
        assert!(
            !found.iter().any(|(_, _, code)| code == "W211"),
            "{dialect}: {found:?}"
        );
        let computed = diagnostics_at(programs[7].0, &dialect, &[]);
        assert!(
            !computed.iter().any(|(_, _, code)| code == "W211"),
            "{dialect}: {computed:?}"
        );
        let unused = diagnostics_at("proc q {} { set unused 5; return ok }\n", &dialect, &[]);
        assert!(
            unused.iter().any(|(_, _, code)| code == "W211"),
            "{dialect}: {unused:?}"
        );
        let missing = diagnostics_at("proc p {} { set missing }\n", &dialect, &[]);
        assert!(
            missing.iter().any(|(_, _, code)| code == "W210"),
            "{dialect}: {missing:?}"
        );
    }
}

/// 8.5's `format %d` takes its digits from that same spelling, so the folder
/// writes `-8` for a literal `INT64_MIN` there and the digits elsewhere
/// (#2485).
#[test]
fn opt_formats_int64_min_as_the_release_formats_it() {
    let source = "puts [format %d -9223372036854775808]\n\
                  puts [format \"%05d %x\" -9223372036854775808 -9223372036854775808]\n";
    let digits = "puts -9223372036854775808\nputs {-9223372036854775808 8000000000000000}";
    for (series, folded) in [
        ("8.4", digits),
        ("8.5", "puts -8\nputs {-0008 8000000000000000}"),
        ("8.6", digits),
        ("9.0", "puts 0\nputs {00000 0}"),
    ] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(optimised.contains(folded), "tcl{series}:\n{optimised}");
    }
    for (series, tclsh) in tclshs_from("8.4") {
        let optimised = statements_of(&opt_under(source, series));
        assert_eq!(
            run_tclsh(&tclsh, &optimised),
            run_tclsh(&tclsh, source),
            "tclsh{series}:\n{optimised}"
        );
    }
}

/// A procedure a condition calls with a variable's name reads and writes
/// that variable through `upvar` (#2415): `if {[bump n] == 2}` sees the `1`
/// stored before it under tclsh 8.4 to 9.1, so `tcl opt` keeps `set n 1` and
/// `tcl diag` reports no W220 on it. The same holds for a callee in a `catch`
/// script, in a condition or a command's words.
#[test]
fn opt_keeps_the_store_an_upvar_callee_reads_in_a_condition() {
    const BUMP: &str = "proc bump {name {by 1}} {upvar 1 $name v; incr v $by}\n";
    let programs = [
        (
            "set n 1\nif {[bump n] == 2} {puts yes} else {puts no}\nputs $n\n",
            "yes\n2\n",
        ),
        (
            "proc p {} {\n    set m 1\n    if {[bump m] == 2} {puts yes} else {puts no}\n    puts $m\n}\np\n",
            "yes\n2\n",
        ),
        (
            "set a 1\nset b 5\nif {[bump a] == 2 && [bump b] == 6} {puts yes}\nputs \"$a $b\"\n",
            "yes\n2 6\n",
        ),
        (
            "proc twice {name} {upvar 1 $name w; bump w; bump w}\nset n 1\nif {[twice n] == 3} {puts yes}\nputs $n\n",
            "yes\n3\n",
        ),
        (
            "set n 1\nif {[catch {bump n} msg]} {puts err} else {puts ok}\nputs $n\n",
            "ok\n2\n",
        ),
        (
            "set n 1\nset r [catch {bump n} msg]\nputs \"$r $n\"\n",
            "0 2\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        let dialect = format!("tcl{series}");
        for (program, printed) in programs {
            let source = format!("{BUMP}{program}");
            assert_eq!(
                run_tclsh(&tclsh, &source),
                Some((true, printed.to_owned())),
                "tclsh{series}:\n{source}"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
            let found = diagnostics_at(&source, &dialect, &[]);
            assert!(
                !found.iter().any(|(_, _, code)| code == "W220"),
                "{dialect}: {source}\n{found:?}"
            );
        }
    }
    // `incr` refuses the string, so `catch` returns 1 and the store is what
    // the program prints last.
    let refused = format!("{BUMP}set n foo\nif {{[catch {{bump n}} msg]}} {{puts err}}\nputs $n\n");
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, &refused),
            Some((true, "err\nfoo\n".to_owned()))
        );
        rewrite_behaves_alike(&refused, series, &tclsh);
    }
}

/// `source` and its `opt` rewrite under `tclsh`: both exit alike and print
/// alike — a fold never turns the program's error into a value.
fn rewrite_behaves_alike(source: &str, series: &str, tclsh: &str) -> String {
    let optimised = statements_of(&opt_under(source, series));
    assert_eq!(
        run_tclsh(tclsh, source),
        run_tclsh(tclsh, &optimised),
        "tclsh{series}:\n{source}\n---\n{optimised}"
    );
    optimised
}

/// A `foreach` or `lmap` list word substitutes once, before the loop binds
/// its variables, and what it writes or unsets is the frame's (#2262):
/// `foreach v [incr n] {}` leaves `n` at 2 under tclsh 8.4 to 9.1, so `tcl
/// opt` keeps `puts $n` rather than folding the stale 1. A braced list word
/// substitutes nothing.
#[test]
fn opt_preserves_variable_effects_of_foreach_list_words() {
    let increment = "proc p {} { set n 1; foreach v [incr n] {}; puts $n }\np\n";
    let unbind = "proc q {} { set x 1; foreach v [unset x] {}; puts [info exists x] }\nq\n";
    let pairs = "proc p {} { set n 1; foreach a [incr n] b [incr n] {}; puts $n }\np\n";
    let literal = "proc p {} { set n 1; foreach v {[incr n]} {}; puts $n }\np\n";
    let top_level = "set n 1\nforeach v [incr n] {}\nputs $n\n";
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, expected) in [
            (increment, "2"),
            (unbind, "0"),
            (pairs, "3"),
            (literal, "1"),
            (top_level, "2"),
        ] {
            assert_eq!(
                run_tclsh(&tclsh, source),
                Some((true, format!("{expected}\n"))),
                "tclsh{series}:\n{source}"
            );
            rewrite_behaves_alike(source, series, &tclsh);
        }
    }
    let lmap = "proc p {} { set n 1; lmap v [incr n] {}; puts $n }\np\n";
    for (series, tclsh) in tclshs_from("8.6") {
        assert_eq!(run_tclsh(&tclsh, lmap), Some((true, "2\n".to_owned())));
        rewrite_behaves_alike(lmap, series, &tclsh);
    }
    let rewritten = statements_of(&opt_under(increment, "8.6"));
    assert!(!rewritten.contains("puts 1"), "{rewritten}");
}

fn assert_tclsh_output(tclsh: &str, program: &str, expected: &str, context: &str) {
    let output = run_tclsh_file(Path::new(tclsh), program).expect("run pinned Tcl");
    assert_eq!(output.exit_code, Some(0), "{context}: {program}");
    assert!(output.stderr.is_empty(), "{context}: {:?}", output.stderr);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        expected,
        "{context}: {program}"
    );
}

/// A computed command word may name `rename`, so a statement whose head is
/// `$cmd`, `{*}$cmd` or `${ns}::rename` (`::rename` where `ns` is empty)
/// leaves `expr` untrusted as an embedded `[$cmd]` does, and O115 keeps the
/// nested `expr` (#2218).
#[test]
fn opt_keeps_the_nested_expr_a_computed_head_may_rebind() {
    const DOUBLE: &str = "proc double_expr {x} {\n    return [expr {[expr {$x * 2}]}]\n}\n";
    const SHADOW: &str = "proc shadow {e} {return \"<$e>\"}\n";
    let programs = [
        (
            "8.4",
            "proc g {a b c} { $a $b $c }\ng rename ::expr ::realexpr\ng rename ::shadow ::expr\n",
        ),
        (
            "8.5",
            "proc g {cmd} { {*}$cmd }\ng {rename ::expr ::realexpr}\ng {rename ::shadow ::expr}\n",
        ),
        (
            "8.5",
            "set c {rename ::expr ::realexpr}\n{*}$c\nset c {rename ::shadow ::expr}\n{*}$c\n",
        ),
        (
            "8.4",
            "proc g {ns} { ${ns}::rename ::expr ::realexpr; ${ns}::rename ::shadow ::expr }\ng {}\n",
        ),
        (
            "8.4",
            "set ns {}\n${ns}::rename ::expr ::realexpr\n${ns}::rename ::shadow ::expr\n",
        ),
    ];
    for (first, rebinds) in programs {
        let source = format!("{DOUBLE}{SHADOW}{rebinds}puts [double_expr 3]\n");
        for (series, tclsh) in tclshs_from(first) {
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
    let uncalled = format!("{DOUBLE}proc g {{cmd}} {{ $cmd }}\n");
    let report = opt_under(&uncalled, "8.6");
    assert!(!report.contains("O115"), "{report}");
}

/// `tcl opt` sees one file, and any script that sources the file can call its
/// procedures afterwards, so no parameter takes the file's own calls' value
/// (#2134, #2522). Each case is a file and a later caller it cannot see: the
/// rewrite followed by that caller runs as the original followed by it does.
#[test]
fn opt_seeds_no_parameter_a_later_caller_can_pass() {
    let cases = [
        (
            "proc bump {name} {\n upvar 1 $name v\n incr v\n}\nset n 1\nbump n\n",
            "set m 8\nbump m\nputs \"$n $m\"\n",
        ),
        (
            "proc p {a} {if {$a} {return 1}; return 2}\nputs [p 0]\n",
            "puts [p 1]\n",
        ),
        (
            "proc up {name k} {upvar 1 $name v; incr v; if {$k > 1} {up v [expr {$k - 1}]}}\n",
            "set a 0\nup a 3\nputs $a\n",
        ),
        (
            "proc up {n} {if {$n} {return nonzero}; relay 0}\nproc relay {n} {up $n}\n",
            "puts [relay 1]\n",
        ),
        (
            "proc a {x} {if {$x} {return yes}; return no}\nproc b {} {a 0}\n",
            "puts [a 1]\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (file, later) in cases {
            let optimised = statements_of(&opt_under(file, series));
            assert_eq!(
                run_tclsh(&tclsh, &format!("{file}{later}")),
                run_tclsh(&tclsh, &format!("{optimised}\n{later}")),
                "tclsh{series}:\n{file}---\n{optimised}"
            );
        }
    }
    let bump = statements_of(&opt_under(cases[0].0, "9.0"));
    assert!(bump.contains("upvar 1 $name v"), "{bump}");
}

#[test]
fn opt_preserves_procedure_binding_at_each_call() {
    let cases = [
        (
            "builtin before and after replacement",
            "proc p {} { set x [string range foobar 0 2]; return $x }\nputs [p]\nproc string {args} { return SHADOW }\nputs [p]\n",
            "foo\nSHADOW\n",
            None,
        ),
        (
            "rooted builtin before and after replacement",
            "proc p {} {set x [::string range foobar 0 2]; return $x}\nputs [p]\nproc string {args} {return SHADOW}\nputs [p]\n",
            "foo\nSHADOW\n",
            None,
        ),
        (
            "global builtin before namespace replacement",
            "namespace eval ops {proc p {} {set x [string range foobar 0 2]; return $x}}\nputs [ops::p]\nproc ops::string {args} {return SHADOW}\nputs [ops::p]\n",
            "foo\nSHADOW\n",
            None,
        ),
        (
            "failed redefinition",
            "proc p {} {set x [string range foobar 0 2]; return $x}\nputs [catch {proc string {{name x y}} {return SHADOW}}]\nputs [p]\n",
            "1\nfoo\n",
            None,
        ),
        (
            "replacement already installed",
            "proc string {args} {return SHADOW}\nproc p {} {set x [string range foobar 0 2]; return $x}\nputs [p]\nputs [p]\n",
            "SHADOW\nSHADOW\n",
            None,
        ),
        (
            "fully qualified noncollision",
            "namespace eval ops {proc string {args} {return LOCAL}}\nputs [::ops::string range foobar 0 2]\n",
            "LOCAL\n",
            Some("puts LOCAL"),
        ),
        (
            "ordinary pure procedure",
            "proc answer {} {return 42}\nputs [answer]\n",
            "42\n",
            Some("puts 42"),
        ),
        (
            "nested call before definition",
            "proc p {} {set x [answer]; return $x}\nputs [catch {p}]\nproc answer {} {return 42}\nputs [p]\n",
            "1\n42\n",
            None,
        ),
        (
            "global procedure before later namespace definition",
            "proc answer {} {return GLOBAL}\nnamespace eval ops {proc p {} {set x [answer]; return $x}}\nputs [ops::p]\nproc ops::answer {} {return LOCAL}\nputs [ops::p]\n",
            "GLOBAL\nLOCAL\n",
            None,
        ),
        (
            "namespace shadow can be absent",
            "proc answer {} {return GLOBAL}\nnamespace eval ops {proc p {} {set x [answer]; return $x}}\nputs [ops::p]\nif {[pid] < 0} {proc ops::answer {} {return LOCAL}}\nputs [ops::p]\n",
            "GLOBAL\nGLOBAL\n",
            None,
        ),
        (
            "namespace shadow can be installed",
            "proc answer {} {return GLOBAL}\nnamespace eval ops {proc p {} {set x [answer]; return $x}}\nputs [ops::p]\nif {[pid] > 0} {proc ops::answer {} {return LOCAL}}\nputs [ops::p]\n",
            "GLOBAL\nLOCAL\n",
            None,
        ),
    ];
    let witnesses = tclshs_from("8.4");
    for (label, source, expected, required_fold) in cases {
        for series in RELEASES {
            let optimised = opt_under(source, series);
            if let Some(required) = required_fold {
                assert!(
                    statements_of(&optimised).contains(required),
                    "{label} tcl{series}: expected {required}\n{optimised}"
                );
            }
            if let Some((_, tclsh)) = witnesses.iter().find(|(release, _)| *release == series) {
                for program in [source, optimised.as_str()] {
                    assert_tclsh_output(tclsh, program, expected, &format!("{label} tcl{series}"));
                }
            }
        }
    }
}

#[test]
fn opt_preserves_local_registry_command_over_global_procedure() {
    let source = concat!(
        "namespace eval ::mathop {proc + args {return SHADOW}}\n",
        "namespace eval ::tcl {proc proof {} {set v [mathop::+ 40 2]; return $v}}\n",
        "puts [::tcl::proof]\n",
    );
    for (release, tclsh) in tclshs_from("8.4") {
        let expected = if release == "8.4" { "SHADOW\n" } else { "42\n" };
        let optimised = opt_under(source, release);
        for program in [source, optimised.as_str()] {
            assert_tclsh_output(&tclsh, program, expected, &format!("tcl{release}"));
        }
    }
}

#[test]
fn opt_preserves_string_replace_bounds_and_release_sensitive_indices() {
    let source = concat!(
        "proc wide_replacement {} {return [string replace abc 0xffffffffffffffff+1 1 X]}\n",
        "puts [list [catch {wide_replacement} result] $result]\n",
        "puts [list [string replace {} -1 0 X] [string replace {} 0 0 X] ",
        "[string replace abc 2 0 X] [string replace abc 1 end ZZ]]\n",
        "set rep [string replace abc 1 1 𝄞]\n",
        "binary scan [encoding convertto utf-8 $rep] H* rephex\n",
        "puts [list [string length $rep] $rephex]\n",
    );
    let optimised84 = statements_of(&opt_under(source, "8.4"));
    assert!(optimised84.contains("puts {X {} abc aZZ}"), "{optimised84}");
    for (series, tclsh) in tclshs_from("8.4") {
        let optimised = rewrite_behaves_alike(source, series, &tclsh);
        assert!(
            optimised.contains("string replace abc 0xffffffffffffffff+1"),
            "{optimised}"
        );
    }
}

/// #2430: `string cat` raises before 8.6, so neither its value nor
/// anything computed from it propagates under 8.5; 8.6 folds the chain.
#[test]
fn opt_does_not_propagate_the_result_of_an_unavailable_subcommand() {
    let source = "proc p {} {
    set x [string cat a b c]
    set y [string length $x]
    return $y
}
puts [p]
";
    let unavailable = statements_of(&opt_under(source, "8.5"));
    assert!(
        unavailable.contains("set x [string cat a b c]"),
        "{unavailable}"
    );
    assert!(
        unavailable.contains("set y [string length $x]"),
        "{unavailable}"
    );
    assert!(unavailable.contains("return $y"), "{unavailable}");

    let available = statements_of(&opt_under(source, "8.6"));
    assert!(available.contains("set x abc"), "{available}");
    assert!(available.contains("set y 3"), "{available}");
    assert!(available.contains("return 3"), "{available}");
}

/// An operator or math function the target release lacks folds nothing:
/// tclsh 8.4.20 rejects `2**3` (`unexpected operator *`), `in`/`ni`
/// (`invalid bareword`) and `max`/`entier`/`isqrt`/`bool` (`unknown math
/// function`); 8.4 to 8.6 reject `lt`/`le`/`gt`/`ge`; 8.5 and 8.6 lack the
/// 9.0 `is*` classifiers; 9.0 lacks 9.1's TIP 745 functions. `eq`/`ne` and
/// `wide` exist from 8.4. Each program prints under every tclsh what its
/// rewrite prints, and a release that has the construct still folds it.
#[test]
fn opt_folds_no_operator_or_function_the_release_lacks() {
    // (expression, value, first release that has it)
    let cases = [
        ("2**3", "8", "8.5"),
        ("1 in {1 2}", "1", "8.5"),
        ("1 ni {1 2}", "0", "8.5"),
        ("\"a\" lt \"b\"", "1", "9.0"),
        ("\"a\" ge \"b\"", "0", "9.0"),
        ("\"a\" eq \"a\"", "1", "8.4"),
        ("\"a\" ne \"b\"", "1", "8.4"),
        ("max(1,2)", "2", "8.5"),
        ("entier(2.5)", "2", "8.5"),
        ("isqrt(17)", "4", "8.5"),
        ("bool(1)", "1", "8.5"),
        ("wide(3)", "3", "8.4"),
        ("isinf(1.0)", "0", "9.0"),
        ("log2(8)", "3.0", "9.1"),
        ("cbrt(8)", "2.0", "9.1"),
    ];
    for (expression, value, since) in cases {
        let source = format!("puts [expr {{{expression}}}]\n");
        for series in RELEASES {
            let optimised = statements_of(&opt_under(&source, series));
            let folded = optimised.contains(&format!("puts {value}"));
            assert_eq!(
                folded,
                series >= since,
                "tcl{series}: `{expression}` folded={folded}\n{optimised}"
            );
        }
        for (series, tclsh) in tclshs_from("8.4") {
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// Jim's `pow` is its `**` operator: jimsh 0.84 prints `8` for `pow(2,3)`
/// and `0` for `pow(2,-1)`, where every tclsh prints `8.0` and `0.5`, so
/// the folder writes neither under Jim and still folds a double operand.
#[test]
fn opt_folds_no_integer_pow_under_jim() {
    let optimised = statements_of(&opt_under_jim(
        "puts [expr {pow(2,3)}]\nputs [expr {pow(2,-1)}]\nputs [expr {pow(2.0,3)}]\n",
    ));
    assert!(
        !optimised.contains("puts 8.0\nputs") && !optimised.contains("puts 0.5"),
        "{optimised}"
    );
    assert!(optimised.trim_end().ends_with("puts 8.0"), "{optimised}");
    let tcl = statements_of(&opt_under("puts [expr {pow(2,3)}]\n", "8.6"));
    assert!(tcl.contains("puts 8.0"), "{tcl}");
}

/// `tcl diag` already reports an operator the release lacks (W003), and an
/// unreachable-branch claim (I230) never rests on a condition the release
/// cannot evaluate: `$x ni {1 2}` raises under tclsh 8.4.
#[test]
fn diag_reports_an_operator_the_release_lacks_and_decides_nothing_with_it() {
    let source = "set x 3\nputs [expr {2**3}]\nif {$x ni {1 2}} { puts no }\n";
    let tcl84 = diagnostics_at(source, "tcl8.4", &[]);
    assert!(tcl84.contains(&(2, 14, "W003".to_owned())), "{tcl84:?}");
    assert!(
        tcl84
            .iter()
            .any(|(line, _, code)| *line == 3 && code == "W003"),
        "{tcl84:?}"
    );
    assert!(
        !tcl84.iter().any(|(_, _, code)| code == "I230"),
        "{tcl84:?}"
    );
    let tcl85 = diagnostics_at(source, "tcl8.5", &[]);
    assert!(
        !tcl85.iter().any(|(_, _, code)| code == "W003"),
        "{tcl85:?}"
    );
    assert!(
        tcl85
            .iter()
            .any(|(line, _, code)| *line == 3 && code == "I230"),
        "{tcl85:?}"
    );
}

/// tclsh 8.4.20 raises on a double literal outside the double range
/// (`4.9e-324`: `floating-point value too large to represent`) and on
/// reading a subnormal back from text (`set x 1e-310; expr {$x * 1}`), but
/// computes and prints a subnormal (`1e-300 * 1e-10` is `1e-310`). Each
/// program's rewrite under 8.4 behaves as the program does, and a computed
/// subnormal is not written as a literal 8.4 cannot read back.
#[test]
fn opt_under_8_4_keeps_what_its_double_range_decides() {
    let programs = [
        "puts [expr {4.9e-324}]\n",
        "puts [expr {1e-310 * 1}]\n",
        "set x 1e-310\nputs [expr {$x * 1}]\n",
        "set y [expr {1e-300 * 1e-10}]\nputs [expr {$y * 1}]\n",
        "puts [expr {1e-400}]\n",
    ];
    for source in programs {
        let optimised = statements_of(&opt_under(source, "8.4"));
        assert!(!optimised.contains("set y 1e-310"), "{optimised}");
        for (series, tclsh) in tclshs_from("8.4").iter().filter(|(s, _)| *s == "8.4") {
            rewrite_behaves_alike(source, series, tclsh);
        }
    }
}

/// `format %g` is C's `%g` at its own default precision, which
/// `tcl_precision` never reaches: after `set tcl_precision 3`, tclsh 8.4.20
/// to 9.1.0 all print `format %g 1.23456` as `1.23456`, while a computed
/// double's own string rep (`format %s [expr {...}]`) is `1.23` through 8.6.
/// So the folder still folds the first and leaves the second under 8.4 to
/// 8.6.
#[test]
fn opt_folds_format_g_whatever_tcl_precision_holds() {
    let source = "set tcl_precision 3\nputs [format %g 1.23456]\n\
                  puts [format %s [expr {1.23456 * 1}]]\n";
    for series in RELEASES {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            optimised.contains("puts 1.23456\n"),
            "tcl{series}:\n{optimised}"
        );
        if series < "9.0" {
            assert!(
                optimised.contains("[expr {1.23456 * 1}]"),
                "tcl{series}:\n{optimised}"
            );
        }
    }
    for (series, tclsh) in tclshs_from("8.4") {
        rewrite_behaves_alike(source, series, &tclsh);
    }
}

/// An `[info exists x]` guard proves the version it tested, not one an
/// `unset` in its body leaves: pinned Tcl 8.4–9.1 raise `can't read "x"` at
/// each W210 case and run every control (#2371).
#[test]
fn existence_guard_does_not_cover_a_later_unset() {
    let w210_lines = |source: &str, dialect: &str| -> Vec<u64> {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter_map(|(line, _, code)| (code == "W210").then_some(line))
            .collect()
    };
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (source, expected) in [
            (
                "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        unset x\n        puts $x\n    }\n}\np\n",
                &[5][..],
            ),
            (
                "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        unset -nocomplain x\n        puts $x\n    }\n}\np\n",
                &[5],
            ),
            (
                "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        unset x\n        return $x\n    }\n}\np\n",
                &[5],
            ),
            (
                "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        puts $x\n    }\n}\np\n",
                &[],
            ),
            (
                "proc p {} {\n    set x 1\n    unset x\n    if {[info exists x]} {\n        puts $x\n    }\n}\np\n",
                &[],
            ),
            // A guard whose test finds the place unbound guards a region
            // that never runs, so nothing in it is read before set: a local
            // no write made, and an element no write made beside one that is.
            (
                "proc p {} {\n    if {[info exists x]} {\n        puts $x\n    }\n}\np\n",
                &[],
            ),
            (
                "proc p {} {\n    set a(k) 1\n    if {[info exists a(j)]} {\n        puts $a(j)\n    }\n}\np\n",
                &[],
            ),
            (
                "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        unset x\n        set x 2\n        puts $x\n    }\n}\np\n",
                &[],
            ),
            (
                "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        unset x\n    }\n    puts $x\n}\np\n",
                &[6],
            ),
            (
                "proc p {c} {\n    set x 1\n    if {$c && [info exists x]} {\n        unset x\n    }\n    puts $x\n}\np 1\n",
                &[6],
            ),
        ] {
            assert_eq!(w210_lines(source, dialect), expected, "{dialect}: {source}");
        }
    }
}

/// A module that shadows `incr` keeps the transfer summaries of the
/// procedures that do not name it, so `tcl opt` folds `puts [c]` to the
/// `puts 1` it gives with no shadow, and keeps the call to `user`, whose
/// `incr y` runs the module's `proc` (#2408). The original and the
/// optimised program print `1`, `shadowed` and `0` under every release.
#[test]
fn opt_folds_a_caller_where_the_module_shadows_a_builtin_it_does_not_name() {
    let source = "proc incr {args} {puts shadowed; return 0}\n\
        proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}\n\
        proc c {} {set x 0; bump x; return $x}\n\
        proc user {} {set y 0; incr y; return $y}\n\
        puts [c]\nputs [user]\n";
    let tclshs = tclshs_from("8.4");
    for series in RELEASES {
        let optimised = statements_of(&opt_under(source, series));
        assert!(optimised.contains("puts 1\n"), "tcl{series}: {optimised}");
        assert!(
            optimised.contains("puts [user]"),
            "tcl{series}: {optimised}"
        );
        for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
            for text in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(tclsh, text),
                    Some((true, "1\nshadowed\n0\n".to_owned())),
                    "tclsh{series}:\n{text}"
                );
            }
        }
    }
}

/// #2268: a read under a computed key (`[info exists a($k)]`, `[set
/// a($k)]`, `$a($k)`) or of the whole array (`array get a`, `parray a`) may
/// observe every element bound where it runs, so the `set a(x) 1` before it
/// is used — in a statement's words, a condition, a `return`, `foreach` or
/// `switch` word, or the body of a `while` whose condition substitutes a
/// command (the tcllib `cmdline.tcl` shape, kept whole as a barrier):
/// `tcl diag` reports no W211 and `tcl opt` keeps the store, so every
/// rewrite prints what tclsh prints. A literal key the program never stores,
/// `a(y)`, observes no other element: W211 still reports `a(x)`, and
/// `tcl opt` agrees and drops the store. Neither does a brace-quoted name,
/// `{a($k)}`, whose key is the two characters `$k`: W211 reports `a(x)` there
/// too, and every rewrite prints what tclsh prints.
#[test]
fn a_computed_key_or_whole_array_read_uses_every_element() {
    let reads = [
        "if {[info exists a($k)]} {puts yes} else {puts no}",
        "puts [info exists a($k)]",
        "if {[info exists a(${k})]} {puts yes}",
        "if {[info exists a([lindex x 0])]} {puts yes}",
        "return [info exists a($k)]",
        "return [set a($k)]",
        "foreach v [info exists a($k)] {puts $v}",
        "switch [info exists a($k)] {1 {puts yes} default {puts no}}",
        "while {[string length $k]} {if {[info exists a($k)]} {puts yes}; break}",
        "puts [set a($k)]",
        "puts $a($k)",
        "set v $a($k); puts $v",
        "puts [array get a]",
        "puts [array names a]",
        "puts [array size a]",
        "parray a",
    ];
    let tclshs = tclshs_from("8.4");
    for read in reads {
        let source = format!("proc p {{k}} {{ set a(x) 1; {read} }}\nputs [p x]\n");
        let found = diagnostics_at(&source, "tcl8.6", &[]);
        assert!(
            !found.iter().any(|(_, _, code)| code == "W211"),
            "the read uses `a(x)`: {found:?}\n{source}"
        );
        for (series, tclsh) in &tclshs {
            let optimised = rewrite_behaves_alike(&source, series, tclsh);
            assert!(
                optimised.contains("set a(x) 1"),
                "tcl{series}:\n{optimised}"
            );
        }
    }
    let control =
        "proc p {} { set a(x) 1; if {[info exists a(y)]} {puts yes} else {puts no} }\np\n";
    assert!(
        diagnostics_at(control, "tcl8.6", &[]).contains(&(1, 17, "W211".to_owned())),
        "{control}"
    );
    for (series, tclsh) in &tclshs {
        let optimised = rewrite_behaves_alike(control, series, tclsh);
        assert!(
            !optimised.contains("set a(x) 1"),
            "tcl{series}:\n{optimised}"
        );
    }
    for braced in [
        "proc p {} { set a(x) 1; if {[info exists {a($k)}]} {puts yes} else {puts no} }\np\n",
        "proc p {} { set a(x) 1; puts [info exists {a($k)}] }\np\n",
    ] {
        assert!(
            diagnostics_at(braced, "tcl8.6", &[]).contains(&(1, 17, "W211".to_owned())),
            "{braced}"
        );
        for (series, tclsh) in &tclshs {
            rewrite_behaves_alike(braced, series, tclsh);
        }
    }
}

/// #2268: an existence check under a computed key never raises, so the read
/// of the array it makes is no read-before-set, whether the array is set on
/// some paths or none: `tcl diag` reports no W210 for it in an `if`
/// condition inside or outside a loop, a statement word or a substitution
/// (the tcllib `docstrip_util.tcl` and `me_cpucore.tcl` shapes), and tclsh
/// runs each program cleanly. A value read under a computed key still reads
/// the array, and its W210 stays when the array is unset; so does a key that
/// itself reads the array's name (`a($a)`, `a([set a])`), which raises before
/// the check runs.
#[test]
fn a_computed_key_existence_check_is_no_read_before_set() {
    let checks = [
        "foreach j {1} {if {[info exists a($k)]} {break}}",
        "if {![info exists a($k)]} {set a($k) 0}",
        "if {[info exists a($k)] && [info exists b($k)]} {puts yes}",
        "puts [info exists a($k)]",
        "info exists a($k)",
        "set r [info exists a(${k},$k)]; puts $r",
    ];
    let tclshs = tclshs_from("8.4");
    for setter in ["", "if {$k eq \"m\"} {set a(m) 1}; "] {
        for check in checks {
            let source = format!("proc p {{k}} {{ {setter}{check} }}\np m\np n\n");
            let found = diagnostics_at(&source, "tcl8.6", &[]);
            assert!(
                !found.iter().any(|(_, _, code)| code == "W210"),
                "an existence check reads nothing unset: {found:?}\n{source}"
            );
            for (series, tclsh) in &tclshs {
                assert!(
                    run_tclsh(tclsh, &source).is_some_and(|(ok, _)| ok),
                    "tcl{series}:\n{source}"
                );
            }
        }
    }
    let read = "proc p {k} { puts $a($k) }\np m\n";
    assert!(
        diagnostics_at(read, "tcl8.6", &[])
            .iter()
            .any(|(_, _, code)| code == "W210"),
        "{read}"
    );
    for read in [
        "proc p {} { if {[info exists a($a)]} {puts yes} }\np\n",
        "proc p {} { puts [info exists a(${a})] }\np\n",
        "proc p {} { set r [info exists a([set a])]; puts $r }\np\n",
    ] {
        assert!(
            diagnostics_at(read, "tcl8.6", &[])
                .iter()
                .any(|(_, _, code)| code == "W210"),
            "the key reads `a`: {read}"
        );
        for (series, tclsh) in &tclshs {
            assert!(
                run_tclsh(tclsh, read).is_some_and(|(ok, _)| !ok),
                "tcl{series} raises:\n{read}"
            );
        }
    }
}

/// `script` run from a file under `tclsh` in the C locale, whose system
/// encoding (`iso8859-1`) Tcl 8.4–8.6 read a script in: its exit code and
/// the bytes it printed.
fn run_tclsh_in_c_locale(tclsh: &str, script: &str) -> (Option<i32>, Vec<u8>) {
    let path = std::env::temp_dir().join(format!(
        "value-transfers-cli-c-locale-{}-{:x}.tcl",
        std::process::id(),
        script.bytes().fold(0u64, |hash, byte| hash
            .wrapping_mul(31)
            .wrapping_add(u64::from(byte)))
    ));
    std::fs::write(&path, script).expect("write the script");
    let output = Command::new(tclsh)
        .arg(&path)
        .env("LC_ALL", "C")
        .env("LANG", "C")
        .output()
        .expect("run tclsh");
    let _ = std::fs::remove_file(&path);
    (output.status.code(), output.stdout)
}

/// #2129, #2248: Tcl 8.4–8.6 read a script in `encoding system`, so under
/// `iso8859-1` a non-ASCII value written into the source reads back as its
/// UTF-8 bytes, where the program computed one character (`format %c 233`
/// prints the byte E9, `puts é` the bytes C3 A9). A rewrite under a target
/// that reads source so (an 8.x release, or `tcl`, which names none) keeps
/// a computed non-ASCII value out of the source; 9.0 reads UTF-8 and folds.
#[test]
fn a_non_ascii_value_stays_out_of_source_a_release_decodes_by_locale() {
    let witnesses = [
        "set s [format %c 233]; puts $s",
        "proc p {} {set s [format %c 233]; return $s}; puts [p]",
        "puts [string repeat \\u00e9 2]",
        "puts [list \\u00e9 a]",
        "puts [lindex [list \\u00e9 a] 0]",
    ];
    for source in witnesses {
        let source = format!("{source}\n");
        let release_less = statements_of(&opt_under(&source, ""));
        assert!(release_less.is_ascii(), "tcl:\n{source}---\n{release_less}");
        for (series, tclsh) in tclshs_from("8.4") {
            let optimised = statements_of(&opt_under(&source, series));
            if series < "9.0" {
                assert!(
                    optimised.is_ascii(),
                    "tcl{series}:\n{source}---\n{optimised}"
                );
            }
            let original = run_tclsh_in_c_locale(&tclsh, &source);
            for rewrite in [&optimised, &release_less] {
                assert_eq!(
                    original,
                    run_tclsh_in_c_locale(&tclsh, rewrite),
                    "tclsh{series}:\n{source}---\n{rewrite}"
                );
            }
        }
    }
    let folded = statements_of(&opt_under("set s [format %c 233]; puts $s\n", "9.0"));
    assert!(folded.contains("puts \u{e9}"), "{folded}");
}

/// `tcl opt --profile full` over `source` under `dialect`, or under the
/// dialect `opt` settles on when none is named.
fn opt_in(source: &str, dialect: Option<&str>) -> String {
    let mut args = vec!["opt", "--source", source, "--profile", "full"];
    if let Some(dialect) = dialect {
        args.extend(["--dialect", dialect]);
    }
    run_tcl(&args)
}

/// `tcl minify --aggressive` over `source` under `dialect`, or under the
/// dialect it settles on when none is named.
fn minify_in(source: &str, dialect: Option<&str>) -> String {
    let mut args = vec!["minify", "--aggressive", "--source", source];
    if let Some(dialect) = dialect {
        args.extend(["--dialect", dialect]);
    }
    run_tcl(&args)
}

/// #2431, #2234, #2373: a profile that names no release (`tcl`, and the
/// one `opt` settles on for a source that names none) stands for every
/// release, so it folds only what each release answers alike. Some release
/// answers each kept witness apart (an 8.5 or 9.0 operator, numeral,
/// command or subcommand, `\x` reading two digits from 8.6, a double 8.4
/// prints in twelve digits), so the rewrite keeps it. It keeps an `if` test
/// they answer apart too, and every tclsh from 8.4 runs that rewrite, its
/// aggressive minification and each folded control's as it runs the source.
#[test]
fn a_release_less_rewrite_keeps_what_the_releases_answer_apart() {
    let kept = [
        "puts [expr {0o17 + 1_000}]",
        "puts [expr {2**3}]",
        "puts [expr {\"a\" in {a b}}]",
        "puts [expr {\"a\" lt \"b\"}]",
        "puts [string cat a b]",
        "puts [string reverse abc]",
        "puts [dict create a 1]",
        "puts [lrepeat 2 x]",
        "puts [lreverse {a b}]",
        "puts [string length \"\\x41424344\"]",
        "puts [expr {0.1 + 0.2}]",
        "set z \"\\x41424344\"; puts [string length $z]",
        "proc p {} {return [expr {10000000000000002.0}]}; puts [p]",
    ];
    // The test the releases answer apart stays; the value it reads may not.
    let tested = [(
        "proc q {x} { if {$x == \"1_000\"} { set y $x; puts \"<$y>\" } else { puts no } }\nq 1000",
        "== \"1_000\"} {",
    )];
    let folded = [
        ("puts [expr {1 + 2}]", "puts 3"),
        ("puts [string length abc]", "puts 3"),
    ];
    let tclshs = tclshs_from("8.4");
    let runs_alike = |source: &str, optimised: &str, dialect: Option<&str>| {
        for (series, tclsh) in &tclshs {
            assert_eq!(
                run_tclsh(tclsh, source),
                run_tclsh(tclsh, optimised),
                "tclsh{series} {dialect:?}:\n{source}"
            );
        }
    };
    for dialect in [Some("tcl"), None] {
        for source in kept {
            let optimised = statements_of(&opt_in(&format!("{source}\n"), dialect));
            assert_eq!(optimised, source, "{dialect:?}");
        }
        for (source, test) in tested {
            let source = format!("{source}\n");
            let optimised = statements_of(&opt_in(&source, dialect));
            assert!(optimised.contains(test), "{dialect:?}:\n{optimised}");
            runs_alike(&source, &optimised, dialect);
            runs_alike(&source, &minify_in(&source, dialect), dialect);
        }
        for (source, expected) in folded {
            let source = format!("{source}\n");
            let optimised = statements_of(&opt_in(&source, dialect));
            assert_eq!(optimised.trim_end(), expected, "{dialect:?}");
            runs_alike(&source, &optimised, dialect);
        }
    }
}

/// #2413: `sharedvar` links a local to the cell both sides of the
/// connection share, so neither write is unused or dead however the events
/// are ordered or read. `tcl diag` reports no W211 or W220 for `mode`, and
/// `tcl opt --profile full` keeps both `set mode` lines, in the issue's
/// order, the reversed order and with a third event reading the cell. The
/// handler's ordinary `set scratch 1`, which nothing reads, still draws W211
/// and is still removed.
#[test]
fn sharedvar_writes_survive_diag_and_opt() {
    const ACCEPTED: &str = "when CLIENT_ACCEPTED {\n    sharedvar mode\n    set mode 1\n    \
                            set scratch 1\n}\n";
    const CONNECTED: &str = "when SERVER_CONNECTED {\n    sharedvar mode\n    \
                             if {$mode == 1} { log local0. \"one\" }\n    set mode 2\n}\n";
    const REQUEST: &str =
        "when HTTP_REQUEST {\n    sharedvar mode\n    log local0. \"mode $mode\"\n}\n";
    for (label, source) in [
        ("issue order", format!("{ACCEPTED}{CONNECTED}")),
        ("reversed", format!("{CONNECTED}{ACCEPTED}")),
        ("third event", format!("{ACCEPTED}{CONNECTED}{REQUEST}")),
    ] {
        let scratch_line = 1 + u64::try_from(
            source[..source.find("set scratch").expect("scratch")]
                .matches('\n')
                .count(),
        )
        .expect("a line number");
        let found = diagnostics_at(&source, "f5-irules", &[]);
        let liveness: Vec<&(u64, u64, String)> = found
            .iter()
            .filter(|(_, _, code)| code == "W211" || code == "W220")
            .collect();
        assert_eq!(
            liveness,
            [&(scratch_line, 9, "W211".to_owned())],
            "{label}: only the unread local is unused\n{source}"
        );

        let optimised = run_tcl(&[
            "opt",
            "--source",
            &source,
            "--profile",
            "full",
            "--dialect",
            "f5-irules",
        ]);
        let statements = statements_of(&optimised);
        assert!(statements.contains("set mode 1"), "{label}: {optimised}");
        assert!(statements.contains("set mode 2"), "{label}: {optimised}");
        assert!(!statements.contains("set scratch"), "{label}: {optimised}");
        assert!(!optimised.contains("O109"), "{label}: {optimised}");
    }
}

/// A procedure that calls one the file defines later has a transfer summary
/// where the load cannot run it first, so `tcl opt` folds `puts [c]` to the
/// `puts 2` it gives with the callee defined first (#2407); the original and
/// the optimised program print `2` under every release. Where `update` runs
/// a stored callback that calls `c` before `bump` exists, the first `twice x`
/// fails inside `catch`, and tclsh prints `0` and then `2`: nothing folds.
/// The same holds where a renamed wrapper runs `c` before `bump` exists. A
/// call through such a wrapper that fails where tclsh fails it (`invalid
/// command name "label"`) keeps the dead store that makes the call.
#[test]
fn opt_folds_through_a_call_to_a_procedure_defined_later() {
    let source = "proc twice {name} {upvar 1 $name w; bump w; bump w}\n\
        proc bump {name} {upvar 1 $name v; incr v}\n\
        proc c {} {set x 0; twice x; return $x}\nputs [c]\n";
    let tclshs = tclshs_from("8.4");
    for series in RELEASES {
        let optimised = statements_of(&opt_under(source, series));
        assert!(optimised.contains("puts 2"), "tcl{series}: {optimised}");
        for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
            for text in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(tclsh, text),
                    Some((true, "2\n".to_owned())),
                    "tclsh{series}:\n{text}"
                );
            }
        }
    }
    let early = "proc twice {name} {upvar 1 $name w; bump w; bump w}\n\
        proc c {} {set x 0; catch {twice x}; return $x}\n\
        after 0 {puts [c]}\nupdate\n\
        proc bump {name} {upvar 1 $name v; incr v}\nputs [c]\n";
    let renamed = "proc twice {name} {upvar 1 $name w; bump w; bump w}\n\
        proc c {} {set x 0; twice x; return $x}\n\
        proc runner {} {puts [c]}\nrename runner early\ncatch {early}\n\
        proc bump {name} {upvar 1 $name v; incr v}\nearly\n";
    let undefined = "proc main {} {set a [label abc]; return 1}\n\
        proc runner {} {main}\nrename runner early\n\
        puts [catch {early} r]\nputs $r\n\
        proc label {x} {return [string length $x]}\nputs [early]\n";
    for (program, kept, printed) in [
        (early, "return $x", "0\n2\n"),
        (renamed, "puts [c]", "2\n"),
        (
            undefined,
            "set a [label abc]",
            "1\ninvalid command name \"label\"\n1\n",
        ),
    ] {
        for series in RELEASES {
            let optimised = statements_of(&opt_under(program, series));
            assert!(optimised.contains(kept), "tcl{series}: {optimised}");
            for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
                for text in [program, optimised.as_str()] {
                    assert_eq!(
                        run_tclsh(tclsh, text),
                        Some((true, printed.to_owned())),
                        "tclsh{series}:\n{text}"
                    );
                }
            }
        }
    }
}

/// `tcl opt` folds a call to a procedure only where the callee is proved to
/// reach its `return` (#2390): an unset read in a statement, a condition, a
/// nested substitution or an expression; an `incr` of a word that is not an
/// integer; a call to a procedure that raises under its literal words; a
/// builtin whose route proves nothing (`string index`); a loop whose pass
/// raises; a `set` with too many words; and an `upvar` into a missing
/// namespace, onto an element of a scalar, onto a local that exists or at a
/// level past the caller each keep the call, and tclsh 8.4 to 9.1
/// raise the same error before and after. A call the callee is proved to
/// complete still folds, through an enumerated loop and an `upvar` too.
#[test]
fn opt_folds_no_call_whose_callee_may_raise_before_its_return() {
    let kept = [
        "proc p {} {set y $undefined; return foo}\nputs [p]\n",
        "proc p {} {if {$undefined} {return foo}; return foo}\nputs [p]\n",
        "proc p {} {set y [string length $undefined]; return foo}\nputs [p]\n",
        "proc q {} {set x [expr {$undef2 * 0}]; return 7}\nputs [q]\n",
        "proc p {a} {incr a; return foo}\nputs [p nope]\n",
        "proc mb {x} {incr x}\nproc c {} {mb foo; return 0}\nputs [c]\n",
        "proc p {a} {string index abc $a; return foo}\nputs [p bogus]\n",
        "proc f {n} {for {set i 0} {$i < $n} {incr i} {incr t x}; return 0}\nputs [f 3]\n",
        "proc b {m} {upvar 1 $m v; incr v}\nproc p {} {set n 1; b ::no::n; return 5}\nputs [p]\n",
        "proc b {m} {set v 0; upvar 1 $m v; incr v}\nproc p {} {set n 1; b n; return 5}\nputs [p]\n",
        "proc b {m} {upvar 2 $m v; incr v}\nproc p {} {set n 1; b n; return 5}\nputs [p]\n",
        "proc b {m} {upvar 1 $m v; return 5}\nproc p {} {set n 1; b n(1); return 7}\nputs [p]\n",
        "set g 1\nproc b {} {upvar #0 g(k) v; return 5}\nproc p {} {b; return 7}\nputs [p]\n",
        "proc p {} {set x 1 2; return foo}\nputs [p]\n",
    ];
    let folded = [
        ("proc p {a} {incr a; return foo}\nputs [p 5]\n", "puts foo"),
        ("proc p {} {set y 1; return $y}\nputs [p]\n", "puts 1"),
        (
            "proc mb {x} {incr x}\nproc c {} {mb 4; return 0}\nputs [c]\n",
            "puts 0",
        ),
        (
            "proc f {n} {set t 0; for {set i 0} {$i < $n} {incr i} {incr t 2}; return $t}\nputs [f 3]\n",
            "puts 6",
        ),
        (
            "proc b {m} {upvar 1 $m v; incr v}\nproc p {} {set n 1; b n; return $n}\nputs [p]\n",
            "puts 2",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for source in kept {
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            assert!(
                !optimised
                    .lines()
                    .any(|line| line.starts_with("puts ") && !line.contains('[')),
                "tcl{series}: the call is folded\n{source}\n---\n{optimised}"
            );
        }
        for (source, call) in folded {
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            assert!(
                optimised.lines().any(|line| line == call),
                "tcl{series}: expected {call}\n{source}\n---\n{optimised}"
            );
        }
    }
}

/// A `return`, `break` or error completion inside a command substitution
/// leaves the script the substitution runs in; it gives the enclosing
/// command no value (#2394). `tcl opt` keeps each such substitution, at the
/// top level and in a procedure, nested in a builtin or list-built, and no
/// call folds to the `return` after it, however the `return` is spelled or
/// preceded. tclsh 8.4 to 9.1 print and exit alike before and after: a
/// procedure returns 7, the error reaches `catch`, and `break` ends the loop.
#[test]
fn opt_folds_no_substitution_that_leaves_its_script() {
    let programs = [
        (
            "proc p {} {set x [string length [return 7]]; return 2}\nputs [p]\n",
            "[return 7]",
        ),
        (
            "proc p {} {set x [return 7]; return 2}\nputs [p]\n",
            "[return 7]",
        ),
        (
            "proc p {} {puts [string length [return 7]]; return 2}\nputs [p]\n",
            "[return 7]",
        ),
        (
            "proc p {} {set x [list [return -code ok 7]]; return 2}\nputs [p]\n",
            "[return -code ok 7]",
        ),
        (
            "proc p {} {set x [string length [return -code error boom]]; return 2}\n\
             puts [catch {p} m]; puts $m\n",
            "[return -code error boom]",
        ),
        (
            "foreach i {1 2} {set x [string length [break]]; puts $i}\nputs done\n",
            "[break]",
        ),
        (
            "proc p {} {set x [expr {[set y 0; return 7] + 1}]; return 2}\nputs [p]\n",
            "puts [p]",
        ),
        (
            "proc p {} {set x [expr {[::return 7] + 1}]; return 2}\nputs [p]\n",
            "puts [p]",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, kept) in programs {
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            assert!(
                optimised.contains(kept),
                "tcl{series}: {kept} is folded\n{source}\n---\n{optimised}"
            );
        }
    }
}

/// A caller's seed reaches a parameter only as the value Tcl passes and only
/// where the callee has not rewritten it (#2386). A frozen loop (`while` or
/// `for` whose condition is a command substitution) that rewrites a parameter
/// reads, in its condition, its body and after it, what an earlier pass
/// wrote; a quoted or backslashed argument seeds its decoded value, a nested
/// call's quotes are no part of the value, and an expanded argument leaves
/// the positions unknown. The loop's rewrite is read before it runs: one
/// that reads the stale seed never ends. tclsh 8.4 to 9.1 print and exit
/// alike before and after; a loop that leaves the parameter alone still
/// folds it.
#[test]
#[ignore = "moves to closed-world surface; see #2850/#2884"]
fn opt_seeds_parameters_with_what_the_callee_receives() {
    let frozen = [
        "while {[llength $l]} {set l [lrange $l 1 end]}",
        "for {} {[llength $l]} {set l [lrange $l 1 end]} {}",
        "for {set l {}} {[llength $l]} {} {}",
    ];
    let seeded = [
        "proc p {a} {puts [string length $a]}\np \"\\{\"\n",
        "proc p {a} {puts [string length $a]}\np a\\tb\n",
        "proc p {a} {puts [string length $a]}\np {a\\\nb}\n",
        "proc p {a} {puts [string length $a]}\nset z [p \"ab\"]\n",
        "proc p {a} {puts [string length $a]}\nset z [p \"a\\tb\"]\n",
        "proc p {a} {puts [string length $a]}\nset z [p {a\\\nb}]\n",
        "proc p {a} {puts [string length $a]}\ncatch {p a\\tb}\n",
        "proc p {a {b x}} {puts [string length $a]}\np {*}{1 2}\n",
        "proc p {a {b x}} {puts [string length $a]}\nset z [p {*}{1 2}]\n",
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for body in frozen {
            let source = format!("proc p {{l}} {{{body}; return $l}}\nputs [p {{1 2 3}}]\n");
            let optimised = statements_of(&opt_under(&source, series));
            assert!(
                optimised.contains(body) && optimised.contains("return $l"),
                "tcl{series}: the loop reads the seed\n{source}\n---\n{optimised}"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
        }
        for source in seeded {
            rewrite_behaves_alike(source, series, &tclsh);
        }
    }
    let kept = "proc p {l} {while {[llength $l]} {set k 9; break}; return $l}\nputs [p kept]\n";
    let optimised = statements_of(&opt_under(kept, "9.0"));
    assert!(optimised.contains("return kept"), "{optimised}");
}

/// A file a program sources that defines `peek`, a command the module cannot
/// see that reads its caller's `s`.
const PEEK_LIB: &str = "proc peek {} {uplevel 1 {puts P$s}}\n";

/// A file a program sources that traces writes to `f` in the frame that
/// sources it, printing each value stored.
const WRITE_TRACE: &str =
    "trace add variable f write {apply {{n1 n2 op} {upvar 1 $n1 v; puts T$v}}}\n";

/// Run `script` under `tclsh` from a fresh directory holding `files`, so a
/// relative `source` finds them.
fn run_tclsh_beside(tclsh: &str, script: &str, files: &[(&str, &str)]) -> Option<(bool, String)> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "value-transfers-cli-beside-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).ok()?;
    for (name, text) in files {
        std::fs::write(dir.join(name), text).ok()?;
    }
    std::fs::write(dir.join("main.tcl"), script).ok()?;
    let output = Command::new(tclsh)
        .arg("main.tcl")
        .current_dir(&dir)
        .env("LC_ALL", "C.UTF-8")
        .output();
    let _ = std::fs::remove_dir_all(&dir);
    let output = output.ok()?;
    Some((
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}

/// Each `(program, printed, kept)`: `tcl opt` keeps the text `kept` under
/// every release from `first`, and the program and its rewrite print
/// `printed` under each reference interpreter, beside `files`.
fn assert_rewrites_keep(first: &str, files: &[(&str, &str)], programs: &[(&str, &str, &str)]) {
    for &(program, _, kept) in programs {
        for series in RELEASES.iter().filter(|&&series| series >= first) {
            let optimised = statements_of(&opt_under(program, series));
            assert!(
                optimised.contains(kept),
                "tcl{series} lost {kept:?}:\n{program}\n---\n{optimised}"
            );
        }
    }
    for (series, tclsh) in tclshs_from(first) {
        for &(program, printed, _) in programs {
            let optimised = statements_of(&opt_under(program, series));
            for text in [program, optimised.as_str()] {
                assert_eq!(
                    run_tclsh_beside(&tclsh, text, files),
                    Some((true, printed.to_owned())),
                    "tclsh{series}:\n{text}"
                );
            }
        }
    }
}

/// #2305: at the top level `x` and `::x` name one variable, so a read of
/// `$::x` observes `set x 1`. Sinking the store into the branch that reads
/// `$x` left the other spelling reading no variable.
#[test]
fn opt_keeps_a_store_a_root_frame_peer_reads() {
    assert_rewrites_keep(
        "8.4",
        &[],
        &[
            (
                "set x 1\nif {[llength $argv] == 9} {puts $x}\nputs $::x\n",
                "1\n",
                "set x 1\nif",
            ),
            (
                "set x 1\nif {[llength $argv] == 9} {puts $x} else {puts $::x}\n",
                "1\n",
                "set x 1\nif",
            ),
        ],
    );
}

/// A store another frame or another name of the same cell observes is not
/// moved into a branch (#2415): an `upvar` callee in the condition reads it,
/// a `global` makes it the program's, and `upvar 0` gives it a second name.
#[test]
fn opt_keeps_a_store_an_alias_observes() {
    assert_rewrites_keep(
        "8.4",
        &[],
        &[
            (
                "proc show {n} {upvar 1 $n v; return $v}\n\
                 proc p {} {set x 1; if {[show x] eq \"9\"} {puts $x}; puts done}\np\n",
                "done\n",
                "set x 1; if",
            ),
            (
                "proc p {} {global x; set x 1; if {[llength $::argv] == 9} {puts $x}}\n\
                 p\nputs $x\n",
                "1\n",
                "set x 1; if",
            ),
            (
                "proc p {} {upvar 0 s t; set s 1\n\
                 if {[llength $::argv] == 9} {puts $s} else {puts $t}}\np\n",
                "1\n",
                "set s 1\nif",
            ),
        ],
    );
}

/// A store only code the module cannot see reads survives: `peek`, defined
/// in a sourced file, reads the caller's `s` through `uplevel`, and a write
/// trace a sourced file adds prints every value stored to `f`, so neither
/// sinking the store nor folding an `append` chain into one store is sound.
#[test]
fn opt_keeps_a_store_only_unseen_code_reads() {
    assert_rewrites_keep(
        "8.4",
        &[("lib.tcl", PEEK_LIB)],
        &[(
            "source lib.tcl\nproc p {} {set s 1; if {[peek] eq \"9\"} {puts $s}}\np\n",
            "P1\n",
            "set s 1; if",
        )],
    );
    assert_rewrites_keep(
        "8.5",
        &[("trace.tcl", WRITE_TRACE)],
        &[
            (
                "proc p {} {source trace.tcl; set f 1\n\
                 if {[llength $::argv] == 9} {puts $f}}\np\n",
                "T1\n",
                "set f 1\nif",
            ),
            (
                "proc p {} {source trace.tcl; set f a; append f b; puts $f}\np\n",
                "Ta\nTab\nab\n",
                "set f a; append f b",
            ),
            (
                "source trace.tcl\nset f a\nappend f b\nputs $f\n",
                "Ta\nTab\nab\n",
                "set f a\nappend f b",
            ),
        ],
    );
}

/// The controls: a store nothing but SSA reads is still sunk, folded and
/// removed, at the top level and in a procedure, including one before a
/// command the module cannot see that the store is overwritten ahead of.
#[test]
fn opt_still_rewrites_a_store_nothing_else_observes() {
    let programs = [
        (
            "proc p {} {set x 1; if {[llength $::argv] == 9} {puts $x}; puts done}\np\n",
            "if {[llength $::argv] == 9} {set x 1; puts $x}",
        ),
        (
            "set x 1\nif {[llength $argv] == 9} {puts $x}\nputs done\n",
            "if {[llength $argv] == 9} {set x 1; puts $x}",
        ),
        ("proc p {} {set s a; append s b; puts $s}\np\n", "set s ab"),
        ("proc p {} {set f 0; set f 1; puts $f}\np\n", "{; set f 1"),
        (
            "source lib.tcl\nproc p {} {set s 1; set s 2; peek}\np\n",
            "{; set s 2; peek}",
        ),
    ];
    for (program, rewritten) in programs {
        for series in RELEASES {
            let optimised = statements_of(&opt_under(program, series));
            assert!(
                optimised.contains(rewritten),
                "tcl{series}:\n{program}\n---\n{optimised}"
            );
        }
    }
    for (series, tclsh) in tclshs_from("8.4") {
        for (program, _) in programs {
            let optimised = statements_of(&opt_under(program, series));
            assert_eq!(
                run_tclsh_beside(&tclsh, program, &[("lib.tcl", PEEK_LIB)]),
                run_tclsh_beside(&tclsh, &optimised, &[("lib.tcl", PEEK_LIB)]),
                "tclsh{series}:\n{program}\n---\n{optimised}"
            );
        }
    }
}
