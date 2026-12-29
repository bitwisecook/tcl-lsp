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

//! The script `tclvm` is given, and the commands piped to it, run as
//! `Tcl_Main` runs them: with no command active, so a completion leaving one
//! is settled as C's `TclEvalEx` settles it there, and an error is reported
//! as tclsh reports it.
//!
//! Every expectation is tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0's
//! stdout, stderr and exit status for the same script.

use std::io::Write as _;
use std::process::{Command, Stdio};

#[test]
fn persists_library_compilation_with_release_and_source_identity() {
    let root = std::env::temp_dir().join(format!("tclvm-library-cache-{}", std::process::id()));
    let library = root.join("library");
    let cache = root.join("cache");
    std::fs::create_dir_all(&library).unwrap();
    let script = library.join("script.tcl");
    let external = root.join("external.tcl");
    std::fs::write(&script, "incr count; return original\n").unwrap();
    std::fs::write(&external, "return external\n").unwrap();
    let run = |release, enabled| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_tclvm"));
        command
            .current_dir(&root)
            .env("TCL_LIBRARY", "library")
            .env("XDG_CACHE_HOME", root.join("user-cache"))
            .env("TCL_LSP_INDEX_CACHE_DIR", &cache)
            .env_remove("TCL_LSP_INDEX_CACHE_DISABLE")
            .args(["--tcl-version", release]);
        if enabled {
            command.arg("--persist-warmup");
        }
        let output = command
            .args([
                "-c",
                "set src [file join $::tcl_library script.tcl]\n\
                 puts [list [source $src] [source $src] $count [source external.tcl]]",
            ])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let saved = || {
        std::fs::read_dir(&cache)
            .unwrap()
            .filter_map(Result::ok)
            .flat_map(|build| {
                std::fs::read_dir(build.path().join("artifacts"))
                    .into_iter()
                    .flatten()
            })
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension().is_some_and(|ext| ext == "redb")
                    && path
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with("vm.library-"))
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(run("8.6", false), "original original 2 external\n");
    assert!(!cache.exists());
    assert_eq!(run("8.6", true), "original original 2 external\n");
    let databases = saved();
    assert_eq!(databases.len(), 1);
    let database = &databases[0];
    let before = tcl_cache::summarize(database).unwrap();
    assert_eq!(before["artifacts"], 1);
    let modified = database.metadata().unwrap().modified().unwrap();
    assert_eq!(run("8.6", true), "original original 2 external\n");
    assert_eq!(database.metadata().unwrap().modified().unwrap(), modified);
    std::fs::write(&script, "incr count; return changed\n").unwrap();
    assert_eq!(run("8.6", true), "changed changed 2 external\n");
    assert_eq!(tcl_cache::summarize(database).unwrap()["artifacts"], 2);
    assert_eq!(run("9.0", true), "changed changed 2 external\n");
    assert_eq!(saved().len(), 2);
    std::fs::remove_dir_all(&root).unwrap();
}

/// Run `script` as the file `script.tcl` (`stdin == false`) or piped to
/// stdin, under `version`; its stdout, stderr and exit status.
fn run(version: &str, script: &str, stdin: bool) -> (String, String, i32) {
    let dir = std::env::temp_dir().join(format!(
        "tclvm-top-level-{}-{}",
        std::process::id(),
        std::thread::current()
            .name()
            .unwrap_or("main")
            .replace("::", "-")
    ));
    std::fs::create_dir_all(&dir).expect("create the script directory");
    std::fs::write(dir.join("script.tcl"), script).expect("write the script");
    let mut command = Command::new(env!("CARGO_BIN_EXE_tclvm"));
    command.args(["--tcl-version", version]).current_dir(&dir);
    if !stdin {
        command.arg("script.tcl");
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run tclvm");
    let mut input = child.stdin.take().expect("piped stdin");
    if stdin {
        input.write_all(script.as_bytes()).expect("write stdin");
    }
    drop(input);
    let output = child.wait_with_output().expect("tclvm exits");
    let _ = std::fs::remove_dir_all(&dir);
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code().unwrap_or(-1),
    )
}

fn assert_releases(releases: &[&str], script: &str, stdin: bool, expected: (&str, &str, i32)) {
    for version in releases {
        let (stdout, stderr, status) = run(version, script, stdin);
        assert_eq!(
            (stdout.as_str(), stderr.as_str(), status),
            expected,
            "{version}"
        );
    }
}

#[test]
fn info_frame_reports_command_locations_and_levels() {
    let script = r"proc location {frame} {
    if {[dict exists $frame file]} {
        dict set frame file [file tail [dict get $frame file]]
    }
    return $frame
}
puts [list root [info frame] [location [info frame 0]]]
proc inspect {} {
    puts [list depth [info frame]]
    puts [list self [location [info frame 0]]]
    puts [list relative [location [info frame -1]]]
    puts [list absolute [location [info frame 1]]]
    eval {puts [list literal [location [info frame 0]]]}
    set script {puts [list dynamic [location [info frame 0]]]}
    eval $script
    uplevel 1 {puts [list redirected [location [info frame 0]]]}
}
inspect
catch {info frame -99} message options
puts [list bad-level $message [dict get $options -errorcode]]
catch {info frame 0 1} message
puts [list arity $message]
";
    let frames = concat!(
        "root 1 {type source line 7 file script.tcl cmd {info frame 0} level 0}\n",
        "depth 2\n",
        "self {type source line 10 file script.tcl cmd {info frame 0} proc ::inspect level 0}\n",
        "relative {type source line 18 file script.tcl cmd inspect level 1}\n",
        "absolute {type source line 18 file script.tcl cmd inspect level 1}\n",
        "literal {type source line 13 file script.tcl cmd {info frame 0} proc ::inspect level 0}\n",
        "dynamic {type eval line 1 cmd {info frame 0} proc ::inspect level 0}\n",
        "redirected {type eval line 1 cmd {info frame 0} proc ::inspect}\n",
    );
    let expected = |error_code| {
        format!(
            "{frames}bad-level {{bad level \"-99\"}} {error_code}\n\
             arity {{wrong # args: should be \"info frame ?number?\"}}\n"
        )
    };
    assert_releases(&["8.5"], script, false, (&expected("NONE"), "", 0));
    assert_releases(
        &["8.6", "9.0", "9.1"],
        script,
        false,
        (&expected("{TCL LOOKUP LEVEL -99}"), "", 0),
    );
    assert_releases(
        &["8.4"],
        "puts [catch {info frame}]\n",
        true,
        ("1\n", "", 0),
    );
}

#[test]
fn literal_uplevel_reports_its_body_location_only_in_a_direct_file() {
    let script = r"proc frame_summary {frame} {
    set file {}
    if {[dict exists $frame file]} {set file [file tail [dict get $frame file]]}
    return [list [dict get $frame type] [dict get $frame line] $file]
}
puts [frame_summary [uplevel 0 {info frame 0}]]
puts [frame_summary [uplevel 0 {
    info frame 0
}]]
set body {info frame 0}
puts [frame_summary [uplevel 0 $body]]
proc compiled {} {uplevel #0 {info frame 0}}
puts [frame_summary [compiled]]
set levels 0
puts [frame_summary [uplevel {*}$levels {info frame 0}]]
puts [frame_summary [uplevel 0 {*}[list {info frame 0}]]]
eval {puts [frame_summary [uplevel 0 {info frame 0}]]}
set evalCmd eval
puts [frame_summary [$evalCmd {uplevel 0 {info frame 0}}]]
eval {puts [frame_summary [set n 1; uplevel 0 {info frame 0}]]}
";
    let file = concat!(
        "source 6 script.tcl\nsource 8 script.tcl\neval 1 {}\neval 1 {}\n",
        "source 15 script.tcl\neval 1 {}\n",
    );
    let tcl85 = format!("{file}source 17 script.tcl\nsource 19 script.tcl\nsource 20 script.tcl\n");
    let later = format!("{file}eval 1 {{}}\neval 1 {{}}\neval 1 {{}}\n");
    assert_releases(&["8.5"], script, false, (&tcl85, "", 0));
    assert_releases(&["8.6", "9.0", "9.1"], script, false, (&later, "", 0));
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        true,
        (
            concat!(
                "eval 1 {}\neval 2 {}\neval 1 {}\neval 1 {}\n",
                "eval 1 {}\neval 1 {}\neval 1 {}\neval 1 {}\neval 1 {}\n",
            ),
            "",
            0,
        ),
    );
}

#[test]
fn info_frame_tracks_source_methods_and_the_current_coroutine_caller() {
    let script = r#"proc describe {frame} {
    set result {}
    foreach key {type line file cmd method class level} {
        if {[dict exists $frame $key]} {
            set value [dict get $frame $key]
            if {$key eq "file"} {set value [file tail $value]}
            lappend result $key $value
        }
    }
    return $result
}
set channel [open sourced.tcl w]
puts $channel {puts [list source [info frame] [describe [info frame 0]]]}
puts $channel {oo::class create C {method where {} {return [info frame 0]}}}
puts $channel {set dynamic {return [info frame 0]}}
puts $channel {oo::define C method dynamic {} $dynamic}
close $channel
source sourced.tcl
set object [C new]
puts [list method [describe [$object where]]]
puts [list dynamic [describe [$object dynamic]]]
proc pause {} {
    puts [list first [info frame] [describe [info frame -1]]]
    yield
    puts [list resumed [info frame] [describe [info frame -1]]]
}
coroutine c pause
c
"#;
    let prefix = concat!(
        "source 2 {type source line 1 file sourced.tcl cmd {info frame 0} level 0}\n",
        "method {type source line 2 file sourced.tcl cmd {info frame 0} method where class ::C level 0}\n",
    );
    let suffix = concat!(
        "first 2 {type source line 27 file script.tcl cmd {coroutine c pause} level 1}\n",
        "resumed 2 {type source line 28 file script.tcl cmd c level 1}\n",
    );
    let expected = |dynamic| {
        format!(
            "{prefix}dynamic {{{dynamic} cmd {{info frame 0}} method dynamic class ::C level 0}}\n{suffix}"
        )
    };
    assert_releases(
        &["8.6"],
        script,
        false,
        (&expected("type source line 4 file sourced.tcl"), "", 0),
    );
    assert_releases(
        &["9.0", "9.1"],
        script,
        false,
        (&expected("type proc line 1"), "", 0),
    );
}

#[test]
fn info_frame_uses_the_release_selected_method_definition_word() {
    let script = r"oo::class create C
set body {return [info frame 0]}
oo::define C method inlineDynamic {} $body
oo::define C {
    method blockDynamic {} $::body
    method blockLiteral {
    } {return [info frame 0]}
}
oo::define C method inlineLiteral {
} {return [info frame 0]}
set dynamicName namedDynamic
oo::define C method $dynamicName {} {return [info frame 0]}
set prefix {C method}
oo::define {*}$prefix expandedPrefix {} {return [info frame 0]}
C create o
foreach method {inlineDynamic blockDynamic blockLiteral inlineLiteral namedDynamic expandedPrefix} {
    set frame [o $method]
    puts [list $method [dict get $frame type] [dict get $frame line] [dict exists $frame file]]
}
";
    assert_releases(
        &["8.6"],
        script,
        false,
        (
            "inlineDynamic source 3 1\nblockDynamic proc 1 0\nblockLiteral source 7 1\ninlineLiteral source 9 1\nnamedDynamic proc 1 0\nexpandedPrefix source 14 1\n",
            "",
            0,
        ),
    );
    assert_releases(
        &["9.0", "9.1"],
        script,
        false,
        (
            "inlineDynamic proc 1 0\nblockDynamic proc 1 0\nblockLiteral source 7 1\ninlineLiteral source 10 1\nnamedDynamic source 12 1\nexpandedPrefix source 14 1\n",
            "",
            0,
        ),
    );
}

#[test]
fn info_frame_counts_separately_evaluated_bodies() {
    let script = r"proc depth {} {expr {[info frame] - 1}}
puts [depth]
if 1 {puts [depth]}
while 1 {puts [depth]; break}
for {set i 0} {$i < 1} {incr i} {puts [depth]}
switch a {a {puts [depth]}}
eval {puts [depth]}
eval {
    if 1 {puts [depth]}
}
proc p {} {eval {if 1 {puts [depth]}; while 1 {puts [depth]; break}}}
p
";
    // A file is evaluated command by command, so each body is apart from it.
    // Before 8.6 `eval` evaluates its script that way as well.
    assert_releases(
        &["8.5"],
        script,
        false,
        ("1\n2\n2\n2\n2\n2\n3\n4\n4\n", "", 0),
    );
    assert_releases(
        &["8.6", "9.0", "9.1"],
        script,
        false,
        ("1\n2\n2\n2\n2\n2\n2\n3\n3\n", "", 0),
    );
    assert_releases(
        &["8.6", "9.0", "9.1"],
        script,
        true,
        ("1\n1\n1\n1\n1\n2\n2\n3\n3\n", "", 0),
    );
}

#[test]
fn info_frame_locates_only_literals_forwarded_by_direct_commands() {
    let script = r#"proc runner {b} {eval $b}
proc place {tag frame} {puts "$tag [dict get $frame type] [dict get $frame line]"}
proc second {a b} {eval $b}
place expanded [second {*}{x} {info frame 0}]
place quoted [runner "info frame 0"]
place escaped [runner info\ frame\ 0]
oo::object create o
oo::objdefine o method m {b} {eval $b}
place method [o m {info frame 0}]
proc body {b} {yield [eval $b]}
place coroutine [coroutine c body {info frame 0}]
proc compiled {} {
    runner {info frame 0}
}
place compiled [compiled]
place inlined [eval {runner {info frame 0}}]
proc resumed {b} {yield; yield [eval $b]}
coroutine d resumed {info frame 0}
place resumed [d]
"#;
    let expected = concat!(
        "expanded source 4\n",
        "quoted source 5\n",
        "escaped source 6\n",
        "method source 9\n",
        "coroutine source 11\n",
        "compiled eval 1\n",
        "inlined eval 1\n",
        "resumed eval 1\n",
    );
    assert_releases(&["8.6", "9.0", "9.1"], script, false, (expected, "", 0));
}

#[test]
fn info_frame_locates_the_words_of_a_literal_expansion() {
    let script = r#"proc place {tag frame} {
    lappend ::placed "$tag [dict get $frame type] [dict get $frame line]"
}
{*}{proc a {} {info frame 0}}
place command [a]
proc b {*}{{} {
    info frame 0
}}
place multi-line [b]
proc c {*}"{} {info frame 0}"
place quoted [c]
proc d {*}{{}} {*}{{info frame 0}}
place two-lists [d]
proc e {*}{{} info\ frame\ 0}
place escaped-element [e]
proc f {*}[list {} {info frame 0}]
place computed [f]
proc g {*}{{} {info frame 0} \
}
place continued [g]
place eval [eval {*}{{info frame 0}}]
proc runner {body} {eval $body}
place forwarded [runner {*}{{info frame 0}}]
place namespace [namespace eval {*}{:: {info frame 0}}]
place apply [apply {*}{{{} {info frame 0}}}]
puts [join $placed \n]
"#;
    let expected = concat!(
        "command source 4\n",
        "multi-line source 7\n",
        "quoted source 10\n",
        "two-lists source 12\n",
        "escaped-element proc 1\n",
        "computed proc 1\n",
        "continued proc 1\n",
        "eval source 21\n",
        "forwarded source 23\n",
        "namespace source 24\n",
        "apply source 25\n",
    );
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn info_frame_locates_class_bodies_by_the_name_word() {
    let script = r#"proc place {tag frame} {
    lappend ::placed "$tag [dict get $frame type] [dict get $frame line]"
}
oo::class create A {
    method m {} {info frame 0}
}
place class [[A new] m]
oo::class create B {*}{{
    method m {} {info frame 0}
}}
place expanded-class [[B new] m]
oo::class create C \
{
    method m {} {info frame 0}
}
place name-line [[C new] m]
set name D
oo::class create $name {
    method m {} {info frame 0}
}
place substituted-name [[D new] m]
interp alias {} class {} oo::class create
class E {
    method m {} {info frame 0}
}
place alias [[E new] m]
set body {
    method m {} {info frame 0}
}
oo::class create F
oo::define F $body
place definition-variable [[F new] m]
oo::objdefine F {*}{method own {} {info frame 0}}
place object-method [F own]
puts [join $placed \n]
"#;
    let expected = concat!(
        "class source 5\n",
        "expanded-class source 9\n",
        "name-line source 13\n",
        "substituted-name proc 1\n",
        "alias source 24\n",
        "definition-variable proc 1\n",
        "object-method source 33\n",
    );
    assert_releases(&["8.6", "9.0", "9.1"], script, false, (expected, "", 0));
}

/// The pinned releases read freed memory here, so there is no reference run.
/// `ObjectRenamedTrace` clears the object's command, which then has no name.
#[test]
fn info_frame_has_no_name_for_a_destroyed_declarer() {
    let script = r"oo::object create o
oo::objdefine o method m {} {rename ::o {}; dict get [info frame 0] object}
puts <[o m]>
";
    assert_releases(&["8.6", "9.0", "9.1"], script, false, ("<>\n", "", 0));
}

#[test]
fn info_frame_locates_aliased_lifecycle_bodies() {
    let script = r"proc record {label frame} {
    puts [list $label [dict get $frame type] [dict get $frame line] [dict exists $frame file]]
}
oo::class create C
interp alias {} define {} oo::define C
define constructor {} \
    {record new [info frame 0]}
define destructor {record end [info frame 0]}
[C new] destroy
";
    assert_releases(
        &["8.6"],
        script,
        false,
        ("new source 7 1\nend proc 1 0\n", "", 0),
    );
    assert_releases(
        &["9.0", "9.1"],
        script,
        false,
        ("new source 7 1\nend source 8 1\n", "", 0),
    );
}

#[test]
fn info_frame_reads_the_caller_of_a_tailcall() {
    let script = r"proc summary {frame} {
    set owner {}
    if {[dict exists $frame proc]} {set owner [dict get $frame proc]}
    list [dict get $frame cmd] $owner
}
proc direct {} {tailcall info frame 0}
proc dynamic {} {
    set dispatch tailcall
    $dispatch info frame 0
}
proc nested {} {direct}
interp alias {} aliased {} direct
puts [list direct [summary [direct]]]
puts [list dynamic [summary [dynamic]]]
puts [list nested [summary [nested]]]
puts [list aliased [summary [aliased]]]
puts [list coroutine [summary [coroutine c direct]]]
";
    assert_releases(
        &["8.6", "9.0", "9.1"],
        script,
        false,
        (
            concat!(
                "direct {direct {}}\n",
                "dynamic {dynamic {}}\n",
                "nested {direct ::nested}\n",
                "aliased {aliased {}}\n",
                "coroutine {{coroutine c direct} {}}\n",
            ),
            "",
            0,
        ),
    );
}

#[test]
fn info_frame_retains_literal_bodies_defined_in_a_namespace() {
    let script = r"namespace eval N {
    proc p {} {return [info frame 0]}
}
set frame [N::p]
dict set frame file [file tail [dict get $frame file]]
puts $frame
";
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (
            "type source line 2 file script.tcl cmd {info frame 0} proc ::N::p level 0\n",
            "",
            0,
        ),
    );
}

#[test]
fn returned_increment_uses_the_substituted_variable_name() {
    let script = r"proc scalar {name} {
    set n 40
    return [incr $name]
}
proc element {name} {
    set a(k) 40
    return [incr ${name}(k)]
}
proc element_key {key amount} {
    set a(k) 40
    return [incr a($key) $amount]
}
proc statement {name} {
    set n 40
    incr $name
}
proc literal {} {
    set a(k) 40
    return [incr a(k)]
}
proc braced {} {
    set {$target} 40
    return [incr {$target}]
}
puts [list [scalar n] [element a] [element_key k 1] [statement n] [literal] [braced]]
";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        ("41 41 41 41 41 41\n", "", 0),
    );
}

#[test]
fn invokehidden_option_table_follows_the_selected_release() {
    let script = r"set child [interp create]
$child eval {proc value {} {return ok}}
$child hide value
foreach options {{} {-global} {-g} {--} {-namespace ::} {-n ::} {-other}} {
    set childCall [linsert $options 0 $child invokehidden]
    lappend childCall value
    set interpCall [linsert $options 0 interp invokehidden $child]
    lappend interpCall value
    set childCode [catch $childCall childResult]
    set interpCode [catch $interpCall interpResult]
    puts [list $options $childCode $childResult $interpCode $interpResult]
}
";
    let common = "{} 0 ok 0 ok\n-global 0 ok 0 ok\n-g 0 ok 0 ok\n-- 0 ok 0 ok\n";
    let legacy = concat!(
        "{-namespace ::} 1 {bad option \"-namespace\": must be -global or --} ",
        "1 {bad option \"-namespace\": must be -global or --}\n",
        "{-n ::} 1 {bad option \"-n\": must be -global or --} ",
        "1 {bad option \"-n\": must be -global or --}\n",
        "-other 1 {bad option \"-other\": must be -global or --} ",
        "1 {bad option \"-other\": must be -global or --}\n",
    );
    let later = concat!(
        "{-namespace ::} 0 ok 0 ok\n{-n ::} 0 ok 0 ok\n",
        "-other 1 {bad option \"-other\": must be -global, -namespace, or --} ",
        "1 {bad option \"-other\": must be -global, -namespace, or --}\n",
    );
    assert_releases(
        &["8.4"],
        script,
        false,
        (&format!("{common}{legacy}"), "", 0),
    );
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (&format!("{common}{later}"), "", 0),
    );
}

#[test]
fn invokehidden_uses_the_last_namespace_option_and_restores_the_context() {
    let script = r"set child [interp create]
$child eval {namespace eval ::ns {set v scoped}; set v root}
$child hide set
foreach options {{} {-global} {-namespace ::ns} {-namespace ns -global} {-global -namespace ns}} {
    set childCall [linsert $options 0 $child invokehidden]
    lappend childCall set v
    set interpCall [linsert $options 0 interp invokehidden $child]
    lappend interpCall set v
    puts [list $options [eval $childCall] [eval $interpCall]]
}
puts [$child invokehidden set v]
";
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (
            "{} root root\n-global root root\n{-namespace ::ns} scoped scoped\n{-namespace ns -global} root root\n{-global -namespace ns} scoped scoped\nroot\n",
            "",
            0,
        ),
    );
}

#[test]
fn tclvm_tcl84_accepts_an_unconstrained_ifneeded_version_mismatch() {
    let script = "package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 3.0 {set ::marker yes; package provide witness 2.0}; set rc [catch {package require witness} result]; puts [list $rc $result [package provide witness] $marker $errorCode]";
    assert_releases(&["8.4"], script, false, ("0 2.0 2.0 yes NONE\n", "", 0));
}

/// The witness for #2485: `INT64_MIN` computed, written as a literal, formatted
/// and read back, and the literals past the wide range.
const WIDE_MIN_SCRIPT: &str = r#"proc p {} {set a [expr {-9223372036854775807-1}]; return "$a [expr {$a + 0}] [format %d $a]"}
set n [expr {-9223372036854775807-1}]
set out [list [expr {-9223372036854775807-1}] [expr {-9223372036854775808}] \
    [expr {wide(-9223372036854775807-1)}] [expr {~9223372036854775807}] \
    [format "%d %i %05d %.3d %+d|%x %X %o %u" $n $n $n $n $n $n $n $n $n] \
    [catch {format %ld $n} r]$r [catch {format "%lld %llx" $n $n} r]$r \
    [list $n [expr {$n + 0}] [expr {$n == -8}] [string equal $n -8]] \
    [expr {9223372036854775808}] [expr {18446744073709551615}] \
    [catch {expr {18446744073709551616}} r]$r [p]]
puts [join $out \n]
"#;

/// 8.4 and 8.5 spell a computed `INT64_MIN` `-8`, 8.4 reads a literal past
/// the wide range modulo 2^64, and 8.5's `format %d` takes its digits from the
/// same spelling (#2485). Measured on tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and
/// 9.1.0.
#[test]
fn int64_min_is_spelled_as_each_release_spells_it() {
    for (releases, expected) in [
        (
            &["8.4"][..],
            r#"-8
-8
-8
-8
-9223372036854775808 -9223372036854775808 -9223372036854775808 -9223372036854775808 -9223372036854775808|8000000000000000 8000000000000000 1000000000000000000000 9223372036854775808
0-9223372036854775808
1bad field specifier "l"
-8 -8 0 1
-8
-1
1integer value too large to represent
-8 -8 -9223372036854775808
"#,
        ),
        (
            &["8.5"][..],
            r"-8
-8
-8
-8
-8 -8 -0008 -008 -8|8000000000000000 8000000000000000 1000000000000000000000 9223372036854775808
0-8
0-8 -8000000000000000
-8 -8 0 1
9223372036854775808
18446744073709551615
018446744073709551616
-8 -8 -8
",
        ),
        (
            &["8.6"][..],
            r"-9223372036854775808
-9223372036854775808
-9223372036854775808
-9223372036854775808
-9223372036854775808 -9223372036854775808 -9223372036854775808 -9223372036854775808 -9223372036854775808|8000000000000000 8000000000000000 1000000000000000000000 9223372036854775808
0-9223372036854775808
0-9223372036854775808 -8000000000000000
-9223372036854775808 -9223372036854775808 0 0
9223372036854775808
18446744073709551615
018446744073709551616
-9223372036854775808 -9223372036854775808 -9223372036854775808
",
        ),
        (
            &["9.0", "9.1"][..],
            r"-9223372036854775808
-9223372036854775808
-9223372036854775808
-9223372036854775808
0 0 00000 000 +0|0 0 0 0
0-9223372036854775808
0-9223372036854775808 -8000000000000000
-9223372036854775808 -9223372036854775808 0 0
9223372036854775808
18446744073709551615
018446744073709551616
-9223372036854775808 -9223372036854775808 0
",
        ),
    ] {
        assert_releases(releases, WIDE_MIN_SCRIPT, false, (expected, "", 0));
    }
}

/// The witness for #2485's double reads, binary fields and sorts: a computed
/// `INT64_MIN` (spelled `-8` on 8.4 and 8.5) and a literal one an integer
/// read has cached (spelled in full everywhere).
const WIDE_MIN_READS_SCRIPT: &str = r"proc wmin {} {set n -9223372036854775807; incr n -1; return $n}
proc lmin {} {set n -9223372036854775808; lsort -integer [list $n]; return $n}
proc hex {b} {binary scan $b H* h; return $h}
set out {}
foreach p {wmin lmin} {
    lappend out [list $p [format %.0f [$p]] [hex [binary format d [$p]]] [hex [binary format d1 [list [$p]]]]]
    lappend out [list $p [hex [binary format w [$p]]] [hex [binary format W1 [list [$p]]]] [hex [binary format i [$p]]] [hex [binary format c1 [list [$p]]]]]
    lappend out [list $p [lsort -integer [list [$p] -9]] [lsort -integer -decreasing -unique [list -9 [$p] -8]]]
    lappend out [list $p [lsort -real [list [$p] -9]] [lsort -real -unique [list -8 [$p]]]]
    lappend out [list $p [catch {return -code [$p]} r] $r]
}
lappend out [lsort -real {0x10 1}]
lappend out [lsort -integer {1 3000000000 -5}]
puts [join $out \n]
";

/// A double read of a held integer parses its spelling on 8.4 and widens the
/// held integer from 8.5; an integer read (a `binary format` integer field, an
/// `lsort -integer` key) takes the held integer on every release (#2485).
/// Measured on tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.
#[test]
fn int64_min_reads_as_each_release_reads_it() {
    for (releases, expected) in [
        (
            &["8.4"][..],
            r#"wmin -8 00000000000020c0 00000000000020c0
wmin 0000000000000080 8000000000000000 00000000 00
wmin {-8 -9} {-8 -9 -8}
wmin {-9 -8} -8
wmin 1 {bad completion code "-8": must be ok, error, return, break, continue, or an integer}
lmin -9223372036854775808 000000000000e0c3 000000000000e0c3
lmin 0000000000000080 8000000000000000 00000000 00
lmin {-9223372036854775808 -9} {-8 -9 -9223372036854775808}
lmin {-9223372036854775808 -9} {-9223372036854775808 -8}
lmin 1 {bad completion code "-9223372036854775808": must be ok, error, return, break, continue, or an integer}
1 0x10
-5 1 3000000000
"#,
        ),
        (
            &["8.5"][..],
            r#"wmin -9223372036854775808 000000000000e0c3 000000000000e0c3
wmin 0000000000000080 8000000000000000 00000000 00
wmin {-8 -9} {-8 -9 -8}
wmin {-8 -9} {-8 -8}
wmin 1 {bad completion code "-8": must be ok, error, return, break, continue, or an integer}
lmin -9223372036854775808 000000000000e0c3 000000000000e0c3
lmin 0000000000000080 8000000000000000 00000000 00
lmin {-9223372036854775808 -9} {-8 -9 -9223372036854775808}
lmin {-9223372036854775808 -9} {-9223372036854775808 -8}
lmin 1 {bad completion code "-9223372036854775808": must be ok, error, return, break, continue, or an integer}
1 0x10
-5 1 3000000000
"#,
        ),
        (
            &["8.6", "9.0", "9.1"][..],
            r#"wmin -9223372036854775808 000000000000e0c3 000000000000e0c3
wmin 0000000000000080 8000000000000000 00000000 00
wmin {-9223372036854775808 -9} {-8 -9 -9223372036854775808}
wmin {-9223372036854775808 -9} {-9223372036854775808 -8}
wmin 1 {bad completion code "-9223372036854775808": must be ok, error, return, break, continue, or an integer}
lmin -9223372036854775808 000000000000e0c3 000000000000e0c3
lmin 0000000000000080 8000000000000000 00000000 00
lmin {-9223372036854775808 -9} {-8 -9 -9223372036854775808}
lmin {-9223372036854775808 -9} {-9223372036854775808 -8}
lmin 1 {bad completion code "-9223372036854775808": must be ok, error, return, break, continue, or an integer}
1 0x10
-5 1 3000000000
"#,
        ),
    ] {
        assert_releases(releases, WIDE_MIN_READS_SCRIPT, false, (expected, "", 0));
    }
}

/// An error leaving the script `tclsh` is given reports its errorInfo, with
/// the file frame, and exits 1.
#[test]
fn file_error_reports_its_error_info() {
    let script = r"proc p {} {
  error deep
}
puts a
p
puts b
";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (
            r"a
",
            r#"deep
    while executing
"error deep"
    (procedure "p" line 2)
    invoked from within
"p"
    (file "script.tcl" line 5)
"#,
            1,
        ),
    );
}

#[test]
fn compiled_catch_body_revalidates_its_local_store() {
    let script = r"proc rebind {} {rename ::set ::stockset; proc ::set args {return NEW}}
proc p {} {list [catch {rebind; set q ORIGINAL} m] $m}
puts [p]
";
    assert_releases(&["8.4"], script, false, ("0 ORIGINAL\n", "", 0));
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        ("0 NEW\n", "", 0),
    );
}

#[test]
fn compiled_list_templates_can_suspend_and_resume() {
    let script = r"proc p {} {set x [list pre[yield PAUSE]post]; return $x}
puts [coroutine co p]
puts [co RESUME]
";
    assert_releases(
        &["8.6", "9.0", "9.1"],
        script,
        false,
        ("PAUSE\npreRESUMEpost\n", "", 0),
    );
}

#[test]
fn compiled_list_replays_only_the_rebound_substitution() {
    let script = r"set ::q 1
set ::reads 0
proc tracedRead args {
    incr ::reads
    if {$::reads == 1} {
        rename ::info ::originalInfo
        proc ::info args {return rebound}
    }
}
trace add variable ::q read tracedRead
proc p {} {
    set answer [list [set ::q] [info exists whatever]]
    puts $answer
}
p
puts reads=$::reads
";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        ("1 rebound\nreads=1\n", "", 0),
    );
}

#[test]
fn compiled_lindex_keeps_earlier_argument_values_during_rebinding() {
    let script = r"set ::q {first second}
set ::reads 0
proc tracedRead args {
    if {[incr ::reads] == 1} {
        rename ::llength ::originalLlength
        proc ::llength args {return 0}
    }
}
trace add variable ::q read tracedRead
proc p {} {lindex [set ::q] INDEX}
puts [p]
puts reads=$::reads
";
    for index in ["[llength {}]", r#""[llength {}]""#] {
        assert_releases(
            &["8.4", "8.5", "8.6", "9.0", "9.1"],
            &script.replace("INDEX", index),
            false,
            ("first\nreads=1\n", "", 0),
        );
    }
}

#[test]
fn compiled_lindex_replays_nested_expressions_in_each_word_form() {
    let script = r"set ::q {first second}
set ::reads 0
proc tracedRead args {
    if {[incr ::reads] == 1} {
        rename ::expr ::originalExpr
        proc ::expr args {return 0}
    }
}
trace add variable ::q read tracedRead
BODY
puts reads=$::reads
";
    for index in ["[expr {1+0}]", r#""[expr {1+0}]""#, "+[expr {1+0}]"] {
        let body = format!("proc p {{}} {{puts start; lindex [set ::q] {index}}}\nputs [p]");
        let script = script.replace("BODY", &body);
        assert_releases(
            &["8.4"],
            &script,
            false,
            ("start\nsecond\nreads=1\n", "", 0),
        );
        assert_releases(
            &["8.5", "8.6", "9.0", "9.1"],
            &script,
            false,
            ("start\nfirst\nreads=1\n", "", 0),
        );
    }
    let eval = script.replace(
        "BODY",
        "puts [eval {puts start; lindex [set ::q] [expr {1+0}]}]",
    );
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        &eval,
        false,
        ("start\nfirst\nreads=1\n", "", 0),
    );
}

#[test]
fn compiled_list_and_lindex_statements_can_suspend_and_resume() {
    let script = r"proc indexComposite {} {lindex a[yield PAUSE] 0}
proc indexScript {} {lindex [set mark 1; yield PAUSE] 0}
proc listComposite {} {list a[yield PAUSE]}
proc listScript {} {list [set mark 1; yield PAUSE]}
foreach name {indexComposite indexScript listComposite listScript} {
    puts [list $name [coroutine co $name] [co RESUME]]
}
";
    assert_releases(
        &["8.6", "9.0", "9.1"],
        script,
        false,
        (
            "indexComposite PAUSE aRESUME\nindexScript PAUSE RESUME\nlistComposite PAUSE aRESUME\nlistScript PAUSE RESUME\n",
            "",
            0,
        ),
    );
}

#[test]
fn compiled_list_arguments_keep_delimiters_inside_nested_scripts() {
    let script = r#"proc listBraced {} {list pre[set x {]}]post; return $x}
proc indexQuoted {} {lindex pre[set x "]"]post 0; return $x}
proc listEscaped {} {list pre[set x \]]post; return $x}
proc listComment {} {list pre[# ] inside a comment
set x ready]post; return $x}
proc listValue {} {set q [list pre[set x {] space}]post]; return $x}
proc listQuotedValue {} {set q [list "pre[set x "]"]post"]; return $x}
puts [listBraced]
puts [indexQuoted]
puts [listEscaped]
puts [listComment]
puts [listValue]
puts [listQuotedValue]
"#;
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        ("]\n]\n]\nready\n] space\n]\n", "", 0),
    );
}

#[test]
fn list_in_an_eval_uses_the_releases_command_entry_rules() {
    let script = r"proc replaceList {} {rename ::list ::originalList; proc ::list args {return NEW}; return X}
puts [eval {list [replaceList]}]
";
    assert_releases(&["8.4", "8.5"], script, false, ("NEW\n", "", 0));
    assert_releases(&["8.6", "9.0", "9.1"], script, false, ("X\n", "", 0));
}

#[test]
fn expanded_list_load_errors_name_the_inner_command() {
    let releases = ["8.5", "8.6", "9.0", "9.1"];
    assert_releases(
        &releases,
        "set r [list {*}$a {*}$b]\n",
        false,
        (
            "",
            r#"can't read "a": no such variable
    while executing
"list {*}$a {*}$b"
    invoked from within
"set r [list {*}$a {*}$b]"
    (file "script.tcl" line 1)
"#,
            1,
        ),
    );
    assert_releases(
        &releases,
        "proc run {} {\n  set a {x y}\n  set r [list {*}$a {*}$b]\n}\nrun\n",
        false,
        (
            "",
            r#"can't read "b": no such variable
    while executing
"list {*}$a {*}$b"
    (procedure "run" line 3)
    invoked from within
"run"
    (file "script.tcl" line 5)
"#,
            1,
        ),
    );
}

#[test]
fn expanded_list_checks_its_operands_in_release_order() {
    let script = r"proc run {} {
    set a [format %c 123]
    set r [list {*}$a {*}$b]
}
catch run result
puts $result
";
    assert_releases(
        &["8.5"],
        script,
        false,
        ("unmatched open brace in list\n", "", 0),
    );
    assert_releases(
        &["8.6", "9.0", "9.1"],
        script,
        false,
        ("can't read \"b\": no such variable\n", "", 0),
    );
}

/// A `return -code error` reaching the file is settled at top level and
/// logs the `return` command.
#[test]
fn file_return_code_error_logs_the_return() {
    let script = r"puts a
return -code error -errorcode {X Y} boom
puts b
";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (
            r"a
",
            r#"boom
    while executing
"return -code error -errorcode {X Y} boom"
    (file "script.tcl" line 2)
"#,
            1,
        ),
    );
}

/// A `break` reaching the top level is `invoked "break" outside of a loop`.
#[test]
fn file_break_is_an_error() {
    let script = r"puts a
break
puts b
";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (
            r"a
",
            r#"invoked "break" outside of a loop
    while executing
"break"
    (file "script.tcl" line 2)
"#,
            1,
        ),
    );
}

/// A `continue` reaching the top level is an error too.
#[test]
fn file_continue_is_an_error() {
    let script = r"continue
";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (
            "",
            r#"invoked "continue" outside of a loop
    while executing
"continue"
    (file "script.tcl" line 1)
"#,
            1,
        ),
    );
}

/// A `return` with a level left after the top level is `command returned
/// bad code: 2`.
#[test]
fn file_return_level_two_is_a_bad_code() {
    let script = r"puts a
return -level 2 hi
puts b
";
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (
            r"a
",
            r#"command returned bad code: 2
    while executing
"return -level 2 hi"
    (file "script.tcl" line 2)
"#,
            1,
        ),
    );
}

/// A plain `return` ends the file without an error.
#[test]
fn file_return_ends_the_file() {
    let script = r"puts a
return val
puts b
";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (
            r"a
", "", 0,
        ),
    );
}

/// The script's own commands are evaluated directly, so each enclosing
/// substitution logs its command as the error leaves it.
#[test]
fn file_substitution_errors_log_each_enclosing_command() {
    let script = r"proc e {} {error x}
set y [string repeat [e] 2]
";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (
            "",
            r#"x
    while executing
"error x"
    (procedure "e" line 1)
    invoked from within
"e"
    invoked from within
"string repeat [e] 2"
    invoked from within
"set y [string repeat [e] 2]"
    (file "script.tcl" line 2)
"#,
            1,
        ),
    );
}

/// A substitution of several commands is logged by its statement too, on
/// the statement's line.
#[test]
fn file_multi_command_substitution_logs_the_statement() {
    let script = r"proc e {} {error x}
puts a

set y [set a 1; e]
";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (
            r"a
",
            r#"x
    while executing
"error x"
    (procedure "e" line 1)
    invoked from within
"e"
    invoked from within
"set y [set a 1; e]"
    (file "script.tcl" line 4)
"#,
            1,
        ),
    );
}

/// A coroutine a top-level statement creates completes as a top-level
/// command does on every resume (C's `auxNumLevels`): its `return` is
/// settled. One created inside another command, `eval` included, is not.
#[test]
fn coroutine_created_at_top_level_settles_as_top_level() {
    let script = r"proc body {} { yield; return -code return x }
proc mk {name} { coroutine $name body }
coroutine c1 body
mk c2
eval {coroutine c3 body}
proc res {name} { list [catch {$name} m o] $m [dict get $o -code] [dict get $o -level] }
puts [list [res c1] [res c2] [res c3]]
";
    assert_releases(
        &["8.6", "9.0", "9.1"],
        script,
        false,
        (
            r"{0 x 0 0} {2 x 0 1} {2 x 0 1}
",
            "",
            0,
        ),
    );
}

/// Piped stdin is read and evaluated a command at a time: an error prints
/// its message, publishes `errorInfo`/`errorCode` and evaluation goes on.
#[test]
fn stdin_is_read_a_command_at_a_time() {
    let script = r"puts a
break
puts b
return -code error x
puts c
error y
puts d
proc p {} {error z}
p
puts $errorInfo
puts $errorCode
";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        true,
        (
            r#"a
b
c
d
z
    while executing
"error z"
    (procedure "p" line 1)
    invoked from within
"p"
NONE
"#,
            r#"invoked "break" outside of a loop
x
y
z
"#,
            0,
        ),
    );
}

#[test]
fn incr_reports_a_missing_parent_namespace_as_a_read() {
    let script = r"namespace eval ::x {}
puts I:[catch {namespace eval ::x {incr rel::cnt}} m]:$m:$::errorCode
puts J:[catch {incr nosuchns::cnt} m]:$m:$::errorCode
puts L:[catch {set nosuchns::cnt 1} m]:$m:$::errorCode
namespace eval ::present {}
puts K:[catch {incr ::present::cnt} m]:$m
";
    assert_releases(
        &["8.4"],
        script,
        false,
        (
            r#"I:1:can't read "rel::cnt": no such variable:NONE
J:1:can't read "nosuchns::cnt": no such variable:NONE
L:1:can't set "nosuchns::cnt": parent namespace doesn't exist:NONE
K:1:can't read "::present::cnt": no such variable
"#,
            "",
            0,
        ),
    );
    assert_releases(
        &["8.5"],
        script,
        false,
        (
            r#"I:1:can't read "rel::cnt": parent namespace doesn't exist:NONE
J:1:can't read "nosuchns::cnt": parent namespace doesn't exist:NONE
L:1:can't set "nosuchns::cnt": parent namespace doesn't exist:NONE
K:0:1
"#,
            "",
            0,
        ),
    );
    assert_releases(
        &["8.6", "9.0", "9.1"],
        script,
        false,
        (
            r#"I:1:can't read "rel::cnt": parent namespace doesn't exist:TCL LOOKUP VARNAME rel::cnt
J:1:can't read "nosuchns::cnt": parent namespace doesn't exist:TCL LOOKUP VARNAME nosuchns::cnt
L:1:can't set "nosuchns::cnt": parent namespace doesn't exist:TCL LOOKUP VARNAME nosuchns::cnt
K:0:1
"#,
            "",
            0,
        ),
    );
}

#[test]
fn a_real_search_reads_tcl_spelling_in_patterns_and_keys() {
    let script = "puts [lsearch -sorted -real {2 16} 0x10]\n\
                  puts [lsearch -sorted -real {2 0x10} 16]\n\
                  puts [lsearch -exact -real {2 16} 0x10]\n\
                  puts [lsearch -exact -real {2 0x10} 16]\n\
                  puts [lsort -real {0x10 2}]\n";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        ("1\n1\n1\n1\n2 0x10\n", "", 0),
    );
}

#[test]
fn double_command_arguments_follow_the_selected_release() {
    let script = r"proc row {name script} {
    set ::errorCode NONE
    set code [catch $script value]
    puts [list $name $code $value $::errorCode]
}
row decimal {format %g 99999999999999999999}
row hexadecimal {format %g 0x10000000000000000}
row negative {format %g -99999999999999999999}
row leading-zero {format %g 09}
row hexadecimal-float {format %g 0x1p3}
row nan {format %g NaN}
row uppercase {format %08G NaN}
row signed {format %+g -NaN}
row lsort {lsort -real {NaN 1}}
row lsearch {lsearch -exact -real {NaN 1} 1}
row invalid {format %g number}
";
    let wide = "decimal 0 1e+20 NONE\nhexadecimal 0 1.84467e+19 NONE\nnegative 0 -1e+20 NONE\n";
    let hexadecimal_float = r#"hexadecimal-float 1 {expected floating-point number but got "0x1p3"} {TCL VALUE NUMBER}
"#;
    let invalid_octal = r#"leading-zero 1 {expected floating-point number but got "09" (looks like invalid octal number)} {TCL VALUE NUMBER}
"#;
    let invalid = r#"invalid 1 {expected floating-point number but got "number"} {TCL VALUE NUMBER}
"#;
    let nan_rows = |error_code| {
        ["nan", "uppercase", "signed", "lsort", "lsearch"]
            .map(|name| format!("{name} 1 {{floating point value is Not a Number}} {error_code}\n"))
            .concat()
    };
    let legacy = r#"leading-zero 0 9 NONE
hexadecimal-float 0 8 NONE
nan 0 nan NONE
uppercase 0 {     NAN} NONE
signed 0 -nan NONE
lsort 0 {NaN 1} NONE
lsearch 0 1 NONE
invalid 1 {expected floating-point number but got "number"} NONE
"#;
    assert_releases(&["8.4"], script, false, (&[wide, legacy].concat(), "", 0));
    for (releases, leading_zero, error_code) in [
        (&["8.5"][..], invalid_octal, "NONE"),
        (&["8.6"][..], invalid_octal, "{TCL VALUE DOUBLE NAN}"),
        (
            &["9.0", "9.1"][..],
            "leading-zero 0 9 NONE\n",
            "{TCL VALUE DOUBLE NAN}",
        ),
    ] {
        let expected = [
            wide,
            leading_zero,
            hexadecimal_float,
            &nan_rows(error_code),
            invalid,
        ]
        .concat();
        assert_releases(releases, script, false, (&expected, "", 0));
    }
}

#[test]
fn negative_dynamic_precision_uses_the_release_format() {
    let script = r"foreach spec {%.*d %.*x %.*i %.*hd %.*ld %-+08.*ld %#+08.*x %.*f %.*g %.*s %03.*s %.*c} {
    puts [list $spec [format $spec -2 0]]
}
puts [list control [format %.*d 0 0] [format %.*x 1 0] [format %.*s 1 text]]
puts [list refused [catch {format %.*d -1 word} value] $value]
";
    let legacy = "%.*d %.0-2ld\n%.*x %.0-2lx\n%.*i %.0-2ld\n%.*hd %.0-2hd\n%.*ld %.0-2ld\n\
        %-+08.*ld %+-8.0-2ld\n%#+08.*x %#+08.0-2lx\n%.*f %.0-2f\n%.*g %.0-2g\n\
        %.*s {  }\n%03.*s 00000\n%.*c \0\ncontrol {} 0 t\n";
    let refused = "refused 1 {expected integer but got \"word\"}\n";
    assert_releases(
        &["8.4"],
        script,
        false,
        (&[legacy, refused].concat(), "", 0),
    );
    let modern = "%.*d 0\n%.*x 0\n%.*i 0\n%.*hd 0\n%.*ld 0\n%-+08.*ld {+0      }\n";
    let controls = "%.*f 0\n%.*g 0\n%.*s {}\n%03.*s 000\n%.*c \0\ncontrol 0 0 t\n";
    for (releases, alternate) in [
        (&["8.5", "8.6"][..], "%#+08.*x {     0x0}\n"),
        (&["9.0", "9.1"][..], "%#+08.*x {       0}\n"),
    ] {
        let expected = [modern, alternate, controls, refused].concat();
        assert_releases(releases, script, false, (&expected, "", 0));
    }
}

#[test]
fn numeric_read_errors_keep_their_value_representation() {
    let script = r"proc row {name script} {
    set ::errorCode NONE
    set code [catch {uplevel 1 $script} value]
    puts [list $name $code $value $::errorCode]
}
set plain [join {0 .5} {}]
row plain-format {format %d $plain}
set number [join {0 .5} {}]
set ignore [expr {$number + 1}]
row held-format {format %d $number}
row held-hex {format %x $number}
row held-sort {lsort -integer [list $number 1]}
row binary {binary format d abc}
set bad abc
row bool {expr {bool($bad)}}
row neg-inf-root {expr {isqrt(-Inf)}}
row pos-inf-root {expr {isqrt(Inf)}}
row min {expr {min($bad,1)}}
row double {expr {double($bad)}}
";
    let value_number = "{TCL VALUE NUMBER}";
    let value_integer = "{TCL VALUE INTEGER}";
    let integer_rows = |plain_code, held_code| {
        [
            ("plain-format", plain_code),
            ("held-format", held_code),
            ("held-hex", held_code),
            ("held-sort", held_code),
        ]
        .map(|(name, code)| format!("{name} 1 {{expected integer but got \"0.5\"}} {code}\n"))
        .concat()
    };
    let legacy = r#"binary 1 {expected floating-point number but got "abc"} NONE
bool 1 {unknown math function "bool"} NONE
neg-inf-root 1 {unknown math function "isqrt"} NONE
pos-inf-root 1 {unknown math function "isqrt"} NONE
min 1 {unknown math function "min"} NONE
double 1 {argument to math function didn't have numeric value} NONE
"#;
    let legacy = [&integer_rows("NONE", "NONE"), legacy].concat();
    assert_releases(&["8.4"], script, false, (&legacy, "", 0));
    for (releases, held, sqrt_code, min_type, min_code) in [
        (
            &["8.5"][..],
            "NONE",
            "NONE",
            "floating-point number",
            "NONE",
        ),
        (
            &["8.6"][..],
            value_integer,
            "{ARITH DOMAIN {domain error: argument not in valid range}}",
            "floating-point number",
            "NONE",
        ),
        (
            &["9.0", "9.1"][..],
            value_integer,
            "{ARITH DOMAIN {domain error: argument not in valid range}}",
            "number",
            value_number,
        ),
    ] {
        let integers = integer_rows(value_number, held);
        let expected = format!(
            "{integers}binary 1 {{expected floating-point number but got \"abc\"}} {value_number}\n\
             bool 1 {{expected boolean value but got \"abc\"}} {value_number}\n\
             neg-inf-root 1 {{square root of negative argument}} {sqrt_code}\n\
             pos-inf-root 1 {{integer value too large to represent}} {{ARITH IOVERFLOW {{integer value too large to represent}}}}\n\
             min 1 {{expected {min_type} but got \"abc\"}} {min_code}\n\
             double 1 {{expected floating-point number but got \"abc\"}} {value_number}\n"
        );
        assert_releases(releases, script, false, (&expected, "", 0));
    }
}

/// #2483: 8.4's `Tcl_GetDoubleFromObj` refuses a spelling `strtod` reads
/// only with `ERANGE`, so `format`, `lsort -real`, `lsearch -real` and
/// `binary format` raise the range error, arithmetic and math functions
/// find no number and `<` compares strings, while the boolean read takes
/// the rounded double. Later releases read each as a number. Measured on
/// tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.
#[test]
fn an_out_of_range_double_string_reads_as_the_release_reads_it() {
    let script = r#"proc probe {x} {
    foreach s {
        {expr {$x * 1}} {expr {sin($x)}} {format %f $x} {lsort -real [list $x 1]}
        {lsearch -exact -real [list $x 1] 1} {string length [binary format d $x]}
        {expr {$x < 1}} {expr {!$x}}
    } {
        set ::errorCode NONE
        set rc [catch $s r]
        puts "$x | $s | $rc $r | $::errorCode"
    }
}
foreach v {1e-320 1e-400 1e400} {
    probe $v
    puts "$v | top < | [expr {$v < 1}]"
}
"#;
    assert_releases(
        &["8.4"],
        script,
        false,
        (
            r#"1e-320 | expr {$x * 1} | 1 can't use floating-point value as operand of "*" | NONE
1e-320 | expr {sin($x)} | 1 argument to math function didn't have numeric value | NONE
1e-320 | format %f $x | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e-320 | lsort -real [list $x 1] | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e-320 | lsearch -exact -real [list $x 1] 1 | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e-320 | string length [binary format d $x] | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e-320 | expr {$x < 1} | 0 0 | NONE
1e-320 | expr {!$x} | 0 0 | NONE
1e-320 | top < | 0
1e-400 | expr {$x * 1} | 1 can't use non-numeric string as operand of "*" | NONE
1e-400 | expr {sin($x)} | 1 argument to math function didn't have numeric value | NONE
1e-400 | format %f $x | 1 floating-point value too small to represent | ARITH UNDERFLOW {floating-point value too small to represent}
1e-400 | lsort -real [list $x 1] | 1 floating-point value too small to represent | ARITH UNDERFLOW {floating-point value too small to represent}
1e-400 | lsearch -exact -real [list $x 1] 1 | 1 floating-point value too small to represent | ARITH UNDERFLOW {floating-point value too small to represent}
1e-400 | string length [binary format d $x] | 1 floating-point value too small to represent | ARITH UNDERFLOW {floating-point value too small to represent}
1e-400 | expr {$x < 1} | 0 0 | NONE
1e-400 | expr {!$x} | 0 1 | NONE
1e-400 | top < | 0
1e400 | expr {$x * 1} | 1 can't use non-numeric string as operand of "*" | NONE
1e400 | expr {sin($x)} | 1 argument to math function didn't have numeric value | NONE
1e400 | format %f $x | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e400 | lsort -real [list $x 1] | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e400 | lsearch -exact -real [list $x 1] 1 | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e400 | string length [binary format d $x] | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e400 | expr {$x < 1} | 0 0 | NONE
1e400 | expr {!$x} | 0 0 | NONE
1e400 | top < | 0
"#,
            "",
            0,
        ),
    );
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (
            r"1e-320 | expr {$x * 1} | 0 1e-320 | NONE
1e-320 | expr {sin($x)} | 0 1e-320 | NONE
1e-320 | format %f $x | 0 0.000000 | NONE
1e-320 | lsort -real [list $x 1] | 0 1e-320 1 | NONE
1e-320 | lsearch -exact -real [list $x 1] 1 | 0 1 | NONE
1e-320 | string length [binary format d $x] | 0 8 | NONE
1e-320 | expr {$x < 1} | 0 1 | NONE
1e-320 | expr {!$x} | 0 0 | NONE
1e-320 | top < | 1
1e-400 | expr {$x * 1} | 0 0.0 | NONE
1e-400 | expr {sin($x)} | 0 0.0 | NONE
1e-400 | format %f $x | 0 0.000000 | NONE
1e-400 | lsort -real [list $x 1] | 0 1e-400 1 | NONE
1e-400 | lsearch -exact -real [list $x 1] 1 | 0 1 | NONE
1e-400 | string length [binary format d $x] | 0 8 | NONE
1e-400 | expr {$x < 1} | 0 1 | NONE
1e-400 | expr {!$x} | 0 1 | NONE
1e-400 | top < | 1
1e400 | expr {$x * 1} | 0 Inf | NONE
1e400 | expr {sin($x)} | 1 domain error: argument not in valid range | ARITH DOMAIN {domain error: argument not in valid range}
1e400 | format %f $x | 0 inf | NONE
1e400 | lsort -real [list $x 1] | 0 1 1e400 | NONE
1e400 | lsearch -exact -real [list $x 1] 1 | 0 1 | NONE
1e400 | string length [binary format d $x] | 0 8 | NONE
1e400 | expr {$x < 1} | 0 0 | NONE
1e400 | expr {!$x} | 0 0 | NONE
1e400 | top < | 0
",
            "",
            0,
        ),
    );
}

/// A double a computation holds is its own value, which 8.4 reads without
/// its spelling: `lsort`/`lsearch -real` and `binary format` take the
/// subnormal `1e-300 * 1e-20` and the exact `0.1 + 0.2`, and refuse only
/// what a list or string read has spelled. Measured on tclsh 8.4.20–9.1.0.
#[test]
fn a_held_double_is_read_without_its_spelling() {
    let script = r#"set d [expr {1e-300 * 1e-20}]
foreach s {
    {lsort -real [list $d 1]}
    {lsearch -exact -real [list $d 1] 1}
    {lsearch -exact -real [list 1 2] $d}
    {lsearch -sorted -real [list $d 1] 1}
    {string length [binary format d $d]}
    {string length [binary format d2 [list $d 1]]}
    {string length [binary format d1 [expr {1e-300 * 1e-20}]]}
    {binary scan [binary format d [expr {0.1 + 0.2}]] H* h; set h}
} {
    set rc [catch $s r]
    puts "$s | $rc $r"
}
set e [expr {1e-300 * 1e-20}]
string length $e
puts "spelled | [catch {lsort -real [list $e 1]} r] $r"
"#;
    let answers = |sorted: &str, d1: &str, spelled: &str| {
        format!(
            r"lsort -real [list $d 1] | 0 {sorted}
lsearch -exact -real [list $d 1] 1 | 0 1
lsearch -exact -real [list 1 2] $d | 0 -1
lsearch -sorted -real [list $d 1] 1 | 0 1
string length [binary format d $d] | 0 8
string length [binary format d2 [list $d 1]] | 0 16
string length [binary format d1 [expr {{1e-300 * 1e-20}}]] | {d1}
binary scan [binary format d [expr {{0.1 + 0.2}}]] H* h; set h | 0 343333333333d33f
spelled | {spelled}
"
        )
    };
    let refused = "1 floating-point value too large to represent";
    let tcl84 = answers("9.99988867183e-321 1", refused, refused);
    assert_releases(&["8.4"], script, false, (&tcl84, "", 0));
    let later = answers("1e-320 1", "0 8", "0 1e-320 1");
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (&later, "", 0),
    );
}

// Issue #2160: entering the inner foreach must initialise its own iterator.
#[test]
fn nested_foreach_enters_complex_inner_loop() {
    let script = r#"proc parse {props sat_props} {
    set snat_type ""
    set snatpool ""
    foreach {k v} $props {
        switch -exact -- $k {
            pool { set pool $v }
            source-address-translation {
                puts [list entered $sat_props]
                foreach {sk sv} $sat_props {
                    puts [list inner $sk $sv]
                    if {$sk eq "type"} { set snat_type $sv }
                    if {$sk eq "pool"} { set snatpool $sv }
                }
            }
        }
    }
    return [list $snat_type $snatpool]
}
puts [parse {pool direct source-address-translation value} {type snat pool /Common/sp_out}]
"#;
    let expected = "entered {type snat pool /Common/sp_out}\ninner type snat\ninner pool /Common/sp_out\nsnat /Common/sp_out\n";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

// Issue #2160: the SCF loader keeps a virtual server's nested
// `source-address-translation` settings.
#[test]
fn scf_loader_keeps_nested_source_address_translation() {
    let loader = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tcl-irule-test/tcl/scf_loader.tcl")
        .canonicalize()
        .expect("scf_loader.tcl");
    let script = format!(
        r"source {{{}}}
set scf {{ltm snatpool /Common/sp_out {{
    members {{
        /Common/10.0.5.1 {{ }}
        /Common/10.0.5.2 {{ }}
    }}
}}
ltm virtual /Common/vs_http {{
    destination /Common/10.0.0.1:80
    pool /Common/web_pool
    source-address-translation {{
        pool /Common/sp_out
        type snat
    }}
}}
}}
puts [list blocks [llength [::scf::_extract_blocks $scf]]]
::scf::load_string $scf
puts [list members [::scf::snatpool_members /Common/sp_out]]
array set info [::scf::virtual_server_info /Common/vs_http]
puts [list fields $info(snat_type) $info(snatpool)]
",
        loader.display()
    );
    let expected =
        "blocks 2\nmembers {/Common/10.0.5.1 /Common/10.0.5.2}\nfields snat /Common/sp_out\n";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        &script,
        false,
        (expected, "", 0),
    );
}

// Issue #2160: a `break` or `continue` laid out after an inner loop must not
// reuse that loop's labels. The guards turn a re-executed `break` into a
// failure instead of an endless loop.
#[test]
fn break_after_an_inner_loop_leaves_the_enclosing_loop() {
    let script = r#"proc guard {} {
    if {[incr ::passes] > 1} { puts runaway; exit 1 }
}
proc outer {} {
    set out {}
    foreach a {1 2 3} {
        foreach q {1 2} { lappend out $a$q }
        if {$a == 3} { guard; break }
    }
    return $out
}
proc after_loop {} {
    foreach q {1 2} { lappend out $q }
    guard
    break
}
proc continue_after_inner {} {
    set out {}
    foreach a {1 2} {
        foreach b {x y} { if {$b eq "y"} { lappend out y } }
        if {$a == 1} { continue }
        lappend out a$a
    }
    return $out
}
set ::passes 0
puts [outer]
set ::passes 0
puts [list [catch after_loop r] $r]
puts [continue_after_inner]
"#;
    let expected = "11 12 21 22 31 32\n1 {invoked \"break\" outside of a loop}\ny y a2\n";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn variable_miss_at_a_second_index_reports_a_non_array() {
    let script = r"set arr(present) 1
proc probe {} {
    upvar #0 arr(absent) missing arr(present) existing
    foreach name {missing existing missing(nested) existing(nested)} {
        set status [catch {set $name} result]
        puts [list $name $status $result]
    }
}
probe
";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (
            r#"missing 1 {can't read "missing": no such variable}
existing 0 1
missing(nested) 1 {can't read "missing(nested)": variable isn't array}
existing(nested) 1 {can't read "existing(nested)": variable isn't array}
"#,
            "",
            0,
        ),
    );
}

/// #2996 C176: `tclvm` reads `[list ${n}(z)]` and `[list $n\(z)]` as
/// `a(z)`, a variable read then literal text, as tclsh 8.4.20-9.1.0 do. The
/// script and their output are the shared parity vector.
#[test]
fn a_braced_or_escaped_name_before_a_paren_is_not_an_element() {
    let data = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tcl-vm/tests/data/tclsh_parity/variable_reference_words"
    );
    let script = std::fs::read_to_string(format!("{data}.tcl")).expect("vector script");
    let expect = std::fs::read_to_string(format!("{data}.expect")).expect("vector output");
    let file = expect
        .split("==== 9.1 file ====\n")
        .nth(1)
        .and_then(|rest| rest.split("\n==== ").next())
        .map(|section| format!("{}\n", section.trim_end_matches('\n')))
        .expect("9.1 file section");
    assert!(file.starts_with("a(z)\na(z)\n"), "{file}");
    for stdin in [false, true] {
        assert_releases(
            &["8.4", "8.5", "8.6", "9.0", "9.1"],
            &script,
            stdin,
            (&file, "", 0),
        );
    }
}

#[test]
fn info_script_tracks_file_and_stdin_context() {
    const RELEASES: &[&str] = &["8.4", "8.5", "8.6", "9.0", "9.1"];
    let script = r"proc script_name {} {info script}
puts [list outer [info script] [script_name]]
puts [list set [info script outer.tcl] [info script]]
set child [open child.tcl w]
puts $child {list [script_name] [info script inner.tcl] [info script]}
close $child
puts [list child [source child.tcl] [info script]]
set child [open child.tcl w]
puts $child {info script transient.tcl; error witness}
close $child
puts [list failed [catch {source child.tcl} result] $result [info script]]
puts [list surplus [catch {info script a b} result] $result [info script]]
rename info show
puts [list renamed [catch {show script a b} result] $result [show script]]
";
    // The file entry and nested-source behavior is identical on all five
    // pinned C Tcl releases, including restoration after an error.
    assert_releases(
        RELEASES,
        script,
        false,
        (
            "outer script.tcl script.tcl\nset outer.tcl outer.tcl\nchild {child.tcl inner.tcl inner.tcl} outer.tcl\nfailed 1 witness outer.tcl\nsurplus 1 {wrong # args: should be \"info script ?filename?\"} outer.tcl\nrenamed 1 {wrong # args: should be \"show script ?filename?\"} outer.tcl\n",
            "",
            0,
        ),
    );
    assert_releases(
        RELEASES,
        "puts [list initial [info script]]\nputs [list set [info script contextual] [info script]]\nputs [list again [info script]]\n",
        true,
        (
            "initial {}\nset contextual contextual\nagain contextual\n",
            "",
            0,
        ),
    );
    assert_releases(
        &["8.6"],
        "info script [format %c 55296]; scan [info script] %c code; puts [list [string length [info script]] $code]\n",
        true,
        ("1 55296\n", "", 0),
    );
}

#[test]
fn info_script_keeps_object_and_is_shared_across_coroutines() {
    let script = r"info script parent
proc inside {} {
    puts [list started [info script]]
    puts [list set [info script child] [info script]]
    yield wait
    puts [list resumed [info script]]
}
puts [list returned [coroutine c inside] [info script]]
puts [list outside [info script outer]]
puts [list end [c] [info script]]
info script [list 12 34]
puts [string match {value is a list *} [tcl::unsupported::representation [info script]]]
";
    assert_releases(
        &["8.6", "9.0", "9.1"],
        script,
        true,
        (
            "started parent\nset child child\nreturned wait child\noutside outer\nresumed outer\nend {} outer\n1\n",
            "",
            0,
        ),
    );
}

#[test]
fn info_script_override_does_not_rename_the_error_frame() {
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        "info script pretend.tcl\nerror witness\n",
        false,
        (
            "",
            "witness\n    while executing\n\"error witness\"\n    (file \"script.tcl\" line 2)\n",
            1,
        ),
    );
}

#[test]
fn direct_source_substitution_normalises_the_shared_filename_object() {
    let script = r"set item word
set spelling [list $item 123]
set setterList [string match {value is a list *} [::tcl::unsupported::representation [info script $spelling]]]
set getterPath [string match {value is a path *} [::tcl::unsupported::representation [info script]]]
set inputPath [string match {value is a path *} [::tcl::unsupported::representation $spelling]]
set frame [info frame 0]
puts [list $setterList $getterPath $inputPath [info script] [file tail [dict get $frame file]]]
";
    assert_releases(
        &["8.6", "9.0", "9.1"],
        script,
        false,
        ("1 1 1 {word 123} {word 123}\n", "", 0),
    );
}

#[test]
fn direct_script_filename_paths_follow_the_working_directory_and_keep_empty_names() {
    let script = r"proc capture {} {
    set isPath [string match {value is a path *} [::tcl::unsupported::representation [info script]]]
    set isPhysical [string equal [dict get [info frame 0] file] [file join [pwd] script.tcl]]
    puts [list initial $isPath $isPhysical [info script]]
}
capture
set spelling relative.tcl
info script $spelling
puts [list before [string equal [dict get [info frame 0] file] [file join [pwd] relative.tcl]]]
file mkdir lower
cd lower
puts [list after [string equal [dict get [info frame 0] file] [file join [pwd] relative.tcl]] $spelling]
set empty {}
info script $empty
set file [dict get [info frame 0] file]
puts [list empty $file [string match {value is a path *} [::tcl::unsupported::representation $empty]]]
";
    assert_releases(
        &["8.6", "9.0", "9.1"],
        script,
        false,
        (
            "initial 1 1 script.tcl\nbefore 1\nafter 1 relative.tcl\nempty {} 1\n",
            "",
            0,
        ),
    );
}

#[test]
fn compiled_source_keeps_the_normalised_filename_on_the_caller_object() {
    let script = r"set channel [open compiled.tcl w]
puts $channel {
    proc capture {} {
        set isPath [string match {value is a path *} [::tcl::unsupported::representation [info script]]]
        set isPhysical [string equal [dict get [info frame 0] file] [file join [pwd] compiled.tcl]]
        list $isPath $isPhysical [info script]
    }
    capture
}
close $channel
set filename [join {compiled tcl} .]
set observed [source $filename]
set callerIsPath [string match {value is a path *} [::tcl::unsupported::representation $filename]]
puts [list $observed $callerIsPath]
set absent [join {./absent tcl} .]
catch {source -encoding badEncoding $absent} missingMessage options
set missingIsPath [string match {value is a path *} [::tcl::unsupported::representation $absent]]
puts [list $missingMessage [dict get $options -errorcode] $missingIsPath]
set existing [join {./compiled tcl} .]
catch {source -encoding badEncoding $existing} encodingMessage options
set encodingIsPath [string match {value is a path *} [::tcl::unsupported::representation $existing]]
puts [list $encodingMessage [dict get $options -errorcode] $encodingIsPath]
";
    assert_releases(
        &["8.6", "9.0", "9.1"],
        script,
        true,
        (
            concat!(
                "{1 1 compiled.tcl} 1\n",
                "{couldn't read file \"./absent.tcl\": no such file or directory} ",
                "{POSIX ENOENT {no such file or directory}} 1\n",
                "{unknown encoding \"badEncoding\"} {TCL LOOKUP ENCODING badEncoding} 1\n",
            ),
            "",
            0,
        ),
    );
}

#[test]
fn info_locals_follows_compiled_slot_order() {
    let script = r"set exterior 7
proc inspect {arg_z arg_a} {
    set local_y 1
    array set local_b {k 2}
    global exterior
    set gone 0
    unset gone
    return [list [info locals] [info locals *_?]]
}
puts [inspect 3 4]
puts [list [info locals]]
";
    for stdin in [true, false] {
        assert_releases(
            &["8.4", "8.5", "8.6", "9.0", "9.1"],
            script,
            stdin,
            (
                "{arg_z arg_a local_y local_b} {arg_z arg_a local_y local_b}\n{}\n",
                "",
                0,
            ),
        );
    }
}

/// A braced word is its own text and an escape is decoded once, for values and
/// for variable names, whichever opcode the command compiles to (#3315).
#[test]
fn typed_commands_store_the_value_of_a_literal_word() {
    let script = r#"proc x {} {return RAN}
proc show args {puts [join $args |]}
proc values {} {
    append s {[x]}; append s "\n" "\x41"; append s {\t}
    append many {$s} {[x]} b\ c
    lappend l {[x]} a\ b "\x41"
    set m {1 2}; lset m 0 {[x]}; lset m 1 "\t"
    set a(k) {}; append a(k) {[x]}; lappend a(l) {$s}
    show $s $many $l $m $a(k) $a(l)
}
values
proc names {} {
    set i 1
    append {a($i)} v; lappend a(\$i) w; append a($i) one; append a({$}) d; append "b\x41" n
    set {c($i)} 5; incr {c($i)}; set c({$}) 2
    show [lsort [array names a]] [set {a($i)}] $a(1) $bA [set {c($i)}] [incr {c($i)} 4] [lsort [array names c]]
    show [info exists {a($i)}] [info exists {a($j)}] [info exists a(\$i)] [info exists a($i)]
    set n(b)c$i v
    show [info exists n] [set n(b)c1]
    unset {a($i)}
    show [lsort [array names a]]
}
names
set m {1 2}; lset m 0 {[x]}; show $m
foreach v {{[x]} \x41} {show $v}
"#;
    let expected = concat!(
        "[x]\n",
        "A\\t|$s[x]b c|{[x]} {a b} A|{[x]} {\t}|[x]|{$s}\n",
        "{$i} 1 {{$}}|v w|one|n|6|10|{$i} {{$}}\n",
        "1|0|1|1\n",
        "0|v\n",
        "1 {{$}}\n",
        "{[x]} 2\n",
        "[x]\n",
        "A\n",
    );
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn dict_writers_store_the_value_of_a_literal_word() {
    let script = r#"proc x {} {return RAN}
proc show args {puts [join $args |]}
proc values {} {
    set d {}
    dict set d k {[x]}; dict append d k "\n"; dict lappend d l {$d} a\ b; dict set d {[x]} "\x41"
    show $d
    dict unset d {[x]}
    dict update d {k} v {append v {[x]}}
    show $d
    dict for {k v} {{[x]} {$d}} {show $k $v}
}
values
set d {}; dict set d k {[x]}; dict append d k "\n"; show $d
"#;
    let expected = concat!(
        "k {[x]\n",
        "} l {{$d} {a b}} {[x]} A\n",
        "k {[x]\n",
        "[x]} l {{$d} {a b}}\n",
        "[x]|$d\n",
        "k {[x]\n",
        "}\n",
    );
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn a_math_function_operand_is_evaluated_only_when_reached() {
    let script = r#"proc q {{r 1}} {puts called; return $r}
proc lazy {x} {
    puts [list [expr {int($x || [q])}] [expr {int(!$x && [q])}] [expr {int($x ? 5 : [q])}]]
    puts [list [expr {round(1.5 + ($x || [q]))}] [expr {hypot(int($x || [q]), 0)}]]
    if {int($x || [q])} {puts taken}
    puts [expr {int([q 3]) + int("[q 4]")}]
}
proc depth {n} {return [expr {int($n == 0 ? 1 : [depth [expr {$n-1}]] + 1)}]}
lazy 1
puts [depth 3]
set x 1
puts [expr {int($x || [q])}]
puts [list [catch {expr {int($x || [error no])}} m] $m [catch {expr {int(0 || [error no])}} m] $m]
"#;
    let expected = concat!(
        "1 0 5\n",
        "3 1.0\n",
        "taken\n",
        "called\n",
        "called\n",
        "7\n",
        "4\n",
        "1\n",
        "0 1 1 no\n",
    );
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn a_switch_keeps_its_result_when_an_arm_substitutes_a_catch() {
    let script = r"proc empty {} {foreach i {} {}; if {1} {}; switch -- 1 {a {puts [catch {} e]} default {set x 1}}}
proc loop {} {foreach i {1 2} {set y $i}; if {1} {}; switch -- a {a {set z [string length [catch {} e]]} default {set x 1}}}
proc late {} {foreach i {} {}; switch -- b {a {set x [catch {error no} e]} default {set x 2}}}
puts <[empty]>[loop][late]
";
    let expected = "<1>12\n";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn an_unset_switch_subject_logs_the_switch() {
    let script = r"proc jump {} {
    foreach n 7 {switch -- $q {a {puts a} default {puts b}}}
}
proc table {} {
    puts -nonewline {}
    switch -- $q {a {puts a} b {puts b} c {puts c}}
}
proc element {} {switch -- $a(k) {a {puts a} default {puts b}}}
proc body {} {
    switch -- a {a {
        puts $q
    } default {puts b}}
}
foreach p {jump table element body} {catch $p; puts $errorInfo}
";
    let expected = concat!(
        "can't read \"q\": no such variable\n",
        "    while executing\n",
        "\"switch -- $q {a {puts a} default {puts b}}\"\n",
        "    (procedure \"jump\" line 2)\n",
        "    invoked from within\n",
        "\"jump\"\n",
        "    invoked from within\n",
        "\"catch $p\"\n",
        "can't read \"q\": no such variable\n",
        "    while executing\n",
        "\"switch -- $q {a {puts a} b {puts b} c {puts c}}\"\n",
        "    (procedure \"table\" line 3)\n",
        "    invoked from within\n",
        "\"table\"\n",
        "    invoked from within\n",
        "\"catch $p\"\n",
        "can't read \"a(k)\": no such variable\n",
        "    while executing\n",
        "\"switch -- $a(k) {a {puts a} default {puts b}}\"\n",
        "    (procedure \"element\" line 1)\n",
        "    invoked from within\n",
        "\"element\"\n",
        "    invoked from within\n",
        "\"catch $p\"\n",
        "can't read \"q\": no such variable\n",
        "    while executing\n",
        "\"puts $q\"\n",
        "    (procedure \"body\" line 3)\n",
        "    invoked from within\n",
        "\"body\"\n",
        "    invoked from within\n",
        "\"catch $p\"\n",
    );
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn name_words_are_built_once_whatever_they_escape_or_brace() {
    let script = r#"proc x {} {puts RAN; return z}
proc a1 {} {set i K; set a(K) 1; set r [incr a\($i)]; list $r [array names a] [info locals]}
proc a2 {} {set i K; set r [incr a($i\)]; list $r [array names a]}
proc a3 {} {set i K; set a\($i) 1; append a\($i) 2; lappend a\($i) 3; incr b\($i); list [array get a] [array get b] [lsort [info locals]]}
proc a4 {} {set i K; set a($i\) 1; append a($i\) 2; lappend a($i\) 3; incr b($i\); list [array get a] [array get b] [lsort [info locals]]}
proc a5 {} {set k K; set a(K) 1; unset a\($k); array names a}
proc g1 {} {global {$k} \$j}
proc g2 {} {global "a b"}
proc g3 {} {upvar 0 q b\ c}
proc g4 {} {set a 1; global b\tc}
proc g5 {} {upvar 0 q "b\nc" r s}
proc i1 {} {set n 5; eval {incr ::g({$i}) 1000; incr ::g({[x]}) $n}; incr ::g({$k}) $n; lsort [array names ::g]}
proc s1 {} {set {a([x])} 2; return [set {a([x])}]}
proc s2 {} {set i K; set {a($i)} 2; set q [set {a($i)}]; set q}
proc s3 {} {set {::zq($k)} 4; set q [set {::zq($k)}]; return $q}
proc f1 {} {foreach {b\x41 c} {1 2} {}; lsort [info locals]}
proc f2 {} {foreach "b\\x41 \$c" {1 2} {}; lsort [info locals]}
proc f3 {} {foreach {a\ b "c d" {$e}} {1 2 3} {}; lsort [info locals]}
proc u1 {} {set o -nocomplain; catch {unset $o nosuch} m; set m}
proc u2 {} {set v 1; catch {unset \-nocomplain nosuch v} m; list $m [info exists v]}
proc u3 {} {set v 1; catch {unset -nocomplain \-- v} m; list $m [info exists v]}
proc u4 {} {set o --; set v 1; catch {unset -nocomplain $o v} m; list $m [info exists v]}
foreach p {a1 a2 a3 a4 a5 g1 g2 g3 g4 g5 i1 s1 s2 s3 f1 f2 f3 u1 u2 u3 u4} {puts "$p [catch $p m] <$m>"}
set i K; set n 5
incr g2({$i}) 1000; incr g2({[x]}) $n; puts [lsort [array names g2]]
"#;
    let expected = concat!(
        "a1 0 <2 K {i a r}>\n",
        "a2 0 <1 K>\n",
        "a3 0 <{K {12 3}} {K 1} {a b i}>\n",
        "a4 0 <{K {12 3}} {K 1} {a b i}>\n",
        "a5 0 <>\n",
        "g1 0 <>\n",
        "g2 0 <>\n",
        "g3 0 <>\n",
        "g4 0 <>\n",
        "g5 0 <>\n",
        "i1 1 <can't read \"i\": no such variable>\n",
        "s1 0 <2>\n",
        "s2 0 <2>\n",
        "s3 0 <4>\n",
        "f1 0 <bA c>\n",
        "f2 0 <{$c} bA>\n",
        "f3 0 <{$e} {a b} {c d}>\n",
        "u1 0 <>\n",
        "u2 0 <{} 0>\n",
        "u3 0 <{} 0>\n",
        "u4 0 <{} 0>\n",
        "RAN\n",
        "{{K}} {{z}}\n",
    );
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn dict_for_decodes_its_variable_names() {
    let script = r"proc p {} {dict for {b\x41 c} {1 2} {}; lsort [info locals]}
puts [p]
";
    let expected = "bA c\n";
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn an_inline_catch_takes_loop_control_and_the_value_of_a_return() {
    let script = r#"proc show args {puts [join $args |]}
proc statements {} {
    set n 0
    foreach i {1 2 3} {catch {break}; show each $i}
    for {set i 0} {$i < 2} {incr i} {catch {set z $i; continue} m; show for $i $z <$m>}
    while {[incr n] < 3} {catch {catch {break}; show inner $n; continue}; show while $n}
    foreach i {1 2} {catch {puts [break]}; catch {list a [continue]}; show nested $i}
    foreach i {1 2} {show value [catch {break}] [catch {set z 5; continue} m] $z}
    foreach i {1 2 3} {catch {continue}; if {$i == 2} break; show after $i}
    foreach i {1 2} {catch {break foo} m; show $m}
}
statements
proc results {code} {
    set v hi
    show [catch {return $v} m] $m [catch {return "$v\n"} m] $m [catch {return {$v}} m] $m
    show [catch {return -code break $v} m] $m [catch {return -code $code $v} m] $m
    show [catch {return -code 7 $v} m] $m [catch {return [string length $v]} m] $m
    show [catch {return $nosuch} m] $m [catch {return} m] <$m> [catch {return a\ b} m] $m
    eval {show [catch {return $v} m] $m}
}
results error
"#;
    let expected = concat!(
        "each|1\n",
        "each|2\n",
        "each|3\n",
        "for|0|0|<>\n",
        "for|1|1|<>\n",
        "inner|1\n",
        "while|1\n",
        "inner|2\n",
        "while|2\n",
        "nested|1\n",
        "nested|2\n",
        "value|3|4|5\n",
        "value|3|4|5\n",
        "after|1\n",
        "wrong # args: should be \"break\"\n",
        "wrong # args: should be \"break\"\n",
        "2|hi|2|hi\n",
        "|2|$v\n",
        "2|hi|2|hi\n",
        "2|hi|2|2\n",
        "1|can't read \"nosuch\": no such variable|2|<>|2|a b\n",
        "2|hi\n",
    );
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn dict_bodies_take_loop_control_and_write_back_when_left_early() {
    let script = r"proc show args {puts [join $args |]}
proc brk {} {return -code break}
proc cont {} {return -code continue}
proc boom {} {error boom}
proc leave {} {return -code return left}
proc loops {} {
    dict for {k v} {a 1 b 2} {show for $k; puts [continue]}
    dict for {k v} {a 1 b 2} {show for $k; cont; show no}
    dict for {k v} {a 1 b 2} {show for $k; brk; show no}
    foreach i {1 2} {
        dict for {k v} {a 1 b 2} {show for $i $k; puts [break]}
        dict for {k v} {a 1 b 2} {catch {break}; show caught $k}
        show after $i
    }
}
loops
proc with {command} {upvar #0 d d; dict with d {incr k; $command; incr k 100}}
proc update {command} {upvar #0 d d; dict update d k v {incr v; $command; incr v 100}}
proc loop {} {
    upvar #0 d d
    foreach i {1 2 3} {dict with d {incr k; puts [continue]}}
    foreach i {1 2 3} {dict update d k v {incr v; puts [break]}}
}
foreach p {with update} {
    foreach c {boom leave brk cont} {
        set d {k 1}
        show $p $c [catch {$p $c} m] $m $d
    }
}
set d {k 1}; loop; show $d
";
    let expected = concat!(
        "for|a\n",
        "for|b\n",
        "for|a\n",
        "for|b\n",
        "for|a\n",
        "for|1|a\n",
        "caught|a\n",
        "caught|b\n",
        "after|1\n",
        "for|2|a\n",
        "caught|a\n",
        "caught|b\n",
        "after|2\n",
        "with|boom|1|boom|k 2\n",
        "with|leave|0|left|k 2\n",
        "with|brk|1|invoked \"break\" outside of a loop|k 2\n",
        "with|cont|1|invoked \"continue\" outside of a loop|k 2\n",
        "update|boom|1|boom|k 2\n",
        "update|leave|0|left|k 2\n",
        "update|brk|1|invoked \"break\" outside of a loop|k 2\n",
        "update|cont|1|invoked \"continue\" outside of a loop|k 2\n",
        "k 5\n",
    );
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn dict_map_takes_loop_control() {
    let script = r#"proc show args {puts [join $args |]}
proc brk {} {return -code break}
proc maps {} {
    show [dict map {k v} {a 1 b 2} {if {$k eq "a"} continue; set v}]
    show [dict map {k v} {a 1 b 2} {show map $k; set r x[brk]}]
    show [dict map {k v} {a 1 b 2} {show $k; set r x[continue]}]
    foreach i {1 2} {show $i [dict map {k v} {a 1 b 2} {list $v [break]}]}
}
maps
"#;
    let expected = concat!("b 2\n", "map|a\n", "\n", "a\n", "b\n", "\n", "1|\n", "2|\n",);
    assert_releases(&["8.6", "9.0", "9.1"], script, false, (expected, "", 0));
}

#[test]
fn dict_write_back_leaves_an_unset_variable_and_rejects_a_value_that_is_no_dict() {
    let script = r#"proc t {script} {puts [catch {uplevel #0 $script} m]:$m}
foreach body {{set d a} {unset d} {set d a; error boom} {set d {}}} {
    foreach command {{dict with d} {dict with d k} {dict update d k v}} {
        foreach form {"%s" "proc p {} {global d; %s}; p"} {
            unset -nocomplain d
            set d {k {j 1}}
            t [format $form [concat $command [list $body]]]
            puts [catch {set d} m]:$m
        }
    }
}
"#;
    let expected = concat!(
        "1:missing value to go with key\n",
        "0:a\n",
        "1:missing value to go with key\n",
        "0:a\n",
        "1:missing value to go with key\n",
        "0:a\n",
        "1:missing value to go with key\n",
        "0:a\n",
        "1:missing value to go with key\n",
        "0:a\n",
        "1:missing value to go with key\n",
        "0:a\n",
        "0:\n",
        "1:can't read \"d\": no such variable\n",
        "0:\n",
        "1:can't read \"d\": no such variable\n",
        "0:\n",
        "1:can't read \"d\": no such variable\n",
        "0:\n",
        "1:can't read \"d\": no such variable\n",
        "0:\n",
        "1:can't read \"d\": no such variable\n",
        "0:\n",
        "1:can't read \"d\": no such variable\n",
        "1:missing value to go with key\n",
        "0:a\n",
        "1:missing value to go with key\n",
        "0:a\n",
        "1:missing value to go with key\n",
        "0:a\n",
        "1:missing value to go with key\n",
        "0:a\n",
        "1:missing value to go with key\n",
        "0:a\n",
        "1:missing value to go with key\n",
        "0:a\n",
        "0:\n",
        "0:k {j 1}\n",
        "0:\n",
        "0:k {j 1}\n",
        "0:\n",
        "0:\n",
        "0:\n",
        "0:\n",
        "0:\n",
        "0:k {j 1}\n",
        "0:\n",
        "0:k {j 1}\n",
    );
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn loop_control_in_the_step_of_a_for() {
    let script = r#"proc a {} {set r {}; for {set i 0} {$i<4} {incr i; if {$i==3} break} {lappend r $i}; list $r $i}
proc b {} {set r {}; for {set i 0} {$i<4} {incr i; if {$i==2} continue; incr i} {lappend r $i}; list $r $i}
proc b2 {} {set r {}; for {set i 0} {$i<4} {incr i; if {$i==1} continue; incr i} {lappend r $i}; list $r $i}
proc c {} {set r {}; foreach j {1 2} {for {set i 0} {$i<4} {incr i; if {$i==2} break} {lappend r $j$i}; lappend r x}; set r}
proc c2 {} {set r {}; foreach j {1 2} {for {set i 0} {$i<4} {incr i; if {$i==2} continue} {lappend r $j$i}; lappend r x}; set r}
proc d {} {set r {}; for {set i 0} {$i<4} {incr i; break} {lappend r $i}; list $r $i}
proc e {} {set r {}; for {set i 0} {$i<4} {incr i; catch {break} m; append r $m} {lappend r $i}; list $r $i}
proc f {} {set r {}; for {break} {1} {} {lappend r x; break}; set r}
proc g {} {set r {}; foreach j {1 2} {for {if {$j==1} break} {1} {} {lappend r $j; break}; lappend r y}; set r}
proc g2 {} {set r {}; foreach j {1 2} {for {if {$j==1} continue} {1} {} {lappend r $j; break}; lappend r y}; set r}
proc h {} {set r {}; for {set i 0} {$i<4} {incr i; for {} 1 {} break} {lappend r $i}; list $r $i}
proc k {} {set r {}; for {set i 0} {$i<4 && [set i]<3} {incr i; foreach q 1 {break}; if {$i>1} {break}} {lappend r $i}; list $r $i}
foreach p {a b b2 c c2 d e f g g2 h k} {puts "$p [catch $p m]:$m"}
set r {}; for {set i 0} {$i<4} {incr i; if {$i==3} break} {lappend r $i}; puts $r
puts [catch {for {set i 0} {$i<4} {incr i; if {$i==3} continue} {lappend r $i}} m]:$m:$r
proc m {} {set r {}; foreach j {1 2 3} {for {set i 0} {$i<9} {incr i; if {$i==2} break; if {$j==2} {continue}} {lappend r $j$i}; if {$j==3} break; lappend r x}; set r}
proc n {} {set r {}; set j 0; while {[incr j]<4} {for {set i 0} {$i<9} {incr i; if {$i==2} break; if {$j==2} {continue}} {lappend r $j$i; if {$i>5} continue}; lappend r x}; set r}
proc o {} {set r {}; for {set k 0} {$k<3} {incr k} {for {set i 0} {$i<9} {incr i; switch $i {2 break 1 {if {$k==1} continue}}} {lappend r $k$i}; lappend r x}; set r}
proc q {} {set r {}; for {set k 0} {$k<3} {incr k; for {set i 0} {$i<9} {incr i; if {$i==2} break} {lappend r $k$i}} {lappend r x$k}; set r}
proc s {} {set r {}; set c break; for {set k 0} {$k<5} {incr k; if {$k==2} $c} {lappend r x$k}; foreach i {1 2} {for {set k 0} {$k<5} {incr k; if {$k==2} {eval $c}} {lappend r $i$k}; lappend r y}; set r}
proc t {} {set r {}; foreach i {1 2} {set c continue; for {set k 0} {$k<5} {incr k; if {$k==2} {eval $c}} {lappend r $i$k}; lappend r y}; set r}
foreach p {m n o q s t} {puts "$p [catch $p m]:$m"}
"#;
    let expected = concat!(
        "a 0:{0 1 2} 3\n",
        "b 0:{0 2} 4\n",
        "b2 1:invoked \"continue\" outside of a loop\n",
        "c 0:10 11 x 20 21 x\n",
        "c2 0:10 11 20 21\n",
        "d 0:0 1\n",
        "e 0:{0 1 2 3} 4\n",
        "f 1:invoked \"break\" outside of a loop\n",
        "g 0:\n",
        "g2 0:2 y\n",
        "h 0:{0 1 2 3} 4\n",
        "k 0:{0 1} 2\n",
        "0 1 2\n",
        "4::0 1 2 0 1 2\n",
        "m 0:10 11 x 20 30 31\n",
        "n 0:10 11 x 20 30 31 x\n",
        "o 0:00 01 x 10 20 21 x\n",
        "q 0:x0 10 11 x1 20 21 x2 30 31\n",
        "s 0:x0 x1 10 11 y 20 21 y\n",
        "t 0:10 11 20 21\n",
    );
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn a_catch_in_a_same_frame_eval_stores_its_variables() {
    let script = r#"proc a {} {set m old; eval {catch {set z 1} m}; list $m}
proc b {} {eval {catch {set z 1} m o}; list $m [dict get $o -code]}
proc c {} {eval {catch {error no} a(k) a(o)}; list $a(k) [dict get $a(o) -code]}
proc d {} {eval {catch {error no} ::nn(k) ::oo; set x 1}; list $::nn(k) [dict get $::oo -code]}
proc e {} {set r {}; foreach i {1 2 3} {eval {catch {break} m\x41 o; lappend r [dict get $o -code] $mA}}; set r}
proc f {} {eval {eval {catch {error q} m}}; set m}
foreach p {a b c d e f} {puts "$p [catch $p m]:$m"}
"#;
    let expected = concat!(
        "a 0:1\n",
        "b 0:1 0\n",
        "c 0:no 1\n",
        "d 0:no 1\n",
        "e 0:3 {} 3 {} 3 {}\n",
        "f 0:q\n",
    );
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn dict_update_reads_its_variable() {
    let script = r"array set e {k 1}
puts [catch {dict update e k v {set v 2}} m]:$m
puts [catch {dict update d k v {set v 1}} m]:$m:[info exists d]
puts [catch {dict with e {set v 2}} m]:$m
proc p {} {array set e {k 1}; list [catch {dict update e k v {set v 2}} m] $m [catch {dict update d k v {set v 1}} m] $m [info exists d]}
proc q {} {array set e {k 1}; list [catch {set r [dict update e k v {set v 2}]} m] $m [catch {set r [dict update d k v {set v 1}]} m] $m [info exists d]}
puts [p]; puts [q]
";
    let expected = concat!(
        "1:can't read \"e\": variable is array\n",
        "1:can't read \"d\": no such variable:0\n",
        "1:can't read \"e\": variable is array\n",
        "1 {can't read \"e\": variable is array} 1 {can't read \"d\": no such variable} 0\n",
        "1 {can't read \"e\": variable is array} 1 {can't read \"d\": no such variable} 0\n",
    );
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn a_completion_leaves_a_word_or_an_expression_whole() {
    let script = r#"proc a1 {} {set r x[return -code break v]y}
proc a2 {} {set r {}; lappend r x[if 1 {return -code 7 v}]y}
proc a3 {} {set r x[return -code error -errorcode {C 3} v]y}
proc a4 {} {set r x[error v INFO {C 4}]y}
proc a5 {} {set r x[return v]y; return no}
proc a6 {} {expr {[return -code break v] + 1}}
proc a7 {} {set e {[return -code 5 v] + 1}; expr $e}
proc a8 {} {set e {"a[return -code error -errorcode {C 8} v]"}; expr $e}
proc a9 {} {set e {[error v I {C 9}]}; expr $e}
proc b2 {} {if {[return -code 5 v]} {}}
proc b3 {} {foreach i {1 2} {set r x[continue]y}; return $i}
proc b5 {} {subst {a[return -code break v]b[continue]c}}
proc b6 {} {set e {$a(x[return -code 5 v])}; expr $e}
foreach p {a1 a2 a3 a4 a5 a6 a7 a8 a9 b2 b3 b5 b6} {
    set errorCode {}
    puts "$p [catch $p m]:$m $errorCode"
}
"#;
    let expected = concat!(
        "a1 3:v \n",
        "a2 7:v \n",
        "a3 1:v C 3\n",
        "a4 1:v C 4\n",
        "a5 0:v \n",
        "a6 3:v \n",
        "a7 5:v \n",
        "a8 1:v C 8\n",
        "a9 1:v C 9\n",
        "b2 5:v \n",
        "b3 0:2 \n",
        "b5 0:avbc \n",
        "b6 5:v \n",
    );
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn a_break_in_a_quoted_operand_leaves_the_expression() {
    let script = r#"proc a1 {} {set r x[return -code break v]y}
proc a2 {} {set r {}; lappend r x[if 1 {return -code 7 v}]y}
proc a3 {} {set r x[return -code error -errorcode {C 3} v]y}
proc a4 {} {set r x[error v INFO {C 4}]y}
proc a5 {} {set r x[return v]y; return no}
proc a6 {} {expr {[return -code break v] + 1}}
proc a7 {} {set e {[return -code 5 v] + 1}; expr $e}
proc a8 {} {set e {"a[return -code error -errorcode {C 8} v]"}; expr $e}
proc a9 {} {set e {[error v I {C 9}]}; expr $e}
proc b1 {} {set e {"a[break]b"}; foreach i {1 2} {expr $e}; return $i}
proc b2 {} {if {[return -code 5 v]} {}}
proc b3 {} {foreach i {1 2} {set r x[continue]y}; return $i}
proc b4 {} {set a(xq) 1; subst {<$a(x[return -code break v])>[break]no}}
proc b5 {} {subst {a[return -code break v]b[continue]c}}
proc b6 {} {set e {$a(x[return -code 5 v])}; expr $e}
foreach p {a1 a2 a3 a4 a5 a6 a7 a8 a9 b1 b2 b3 b4 b5 b6} {
    set errorCode {}
    puts "$p [catch $p m]:$m $errorCode"
}
"#;
    let expected = concat!(
        "a1 3:v \n",
        "a2 7:v \n",
        "a3 1:v C 3\n",
        "a4 1:v C 4\n",
        "a5 0:v \n",
        "a6 3:v \n",
        "a7 5:v \n",
        "a8 1:v C 8\n",
        "a9 1:v C 9\n",
        "b1 0:1 \n",
        "b2 5:v \n",
        "b3 0:2 \n",
        "b4 0:<v> \n",
        "b5 0:avbc \n",
        "b6 5:v \n",
    );
    assert_releases(&["8.6", "9.0", "9.1"], script, false, (expected, "", 0));
}

#[test]
fn an_index_in_an_expression_read_at_run_time_is_substituted() {
    let script = r#"proc c1 {} {set a(x1) 5; set q 1; set e {$a(x$q) + 1}; expr $e}
proc c2 {} {set a(x1) 5; set q 1; set e {$a(x[set q]) + 1}; expr $e}
proc c3 {} {set a(1) 5; set q 1; set e {$a([set q]) + 1}; expr $e}
proc c4 {} {set a(1) 5; set q 1; set e {$a([set q])>3}; if $e {return yes}; return no}
proc c5 {} {set a(1) 5; set q 1; set b(z) 1; set e {$a($b([string index z 0]))}; expr $e}
proc c6 {} {set a(1) 5; set q 1; expr {$a([set q]) + 1}}
proc c7 {} {set a(1) 5; set q 1; set e {"$a([set q])"}; expr $e}
proc c8 {} {set a(x\ y) 5; set e {$a(x\ y)}; expr $e}
foreach p {c1 c2 c3 c4 c5 c6 c7 c8} {puts "$p [catch $p m]:$m"}
"#;
    let expected = concat!(
        "c1 0:6\n",
        "c2 0:6\n",
        "c3 0:6\n",
        "c4 0:yes\n",
        "c5 0:5\n",
        "c6 0:6\n",
        "c7 0:5\n",
        "c8 0:5\n",
    );
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn a_bare_dollar_before_a_quote_is_word_text() {
    let script = r#"proc lb args {puts [llength $args]:[join $args |]}
lb x"$" y
lb x"$"y" z
lb $"a b" [lb q"$" r]
set a("$") 1
lb [array names a] [switch -glob -- a"$" {a"$" {set r hit} default {set r miss}}]
"#;
    let expected = concat!(
        "2:x\"$\"|y\n",
        "2:x\"$\"y\"|z\n",
        "2:q\"$\"|r\n",
        "3:$\"a|b\"|\n",
        "2:{\"$\"}|hit\n",
    );
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn a_blank_inside_a_reference_is_part_of_the_word() {
    let script = r#"proc a {} {set {a(x y)} 1; list [string length $a(x y)] [string length "$a(x y)"]}
proc b {} {set {a(x y)} 1; set r [string length $a(x y)]}
proc c {} {set {o]p} 12; set r [string length ${o]p}]}
proc d {} {set {o p} 12; set r [lindex [list ${o p}x z] 0]; list $r [catch {string length ${o p}} m] $m}
proc e {} {set {o p} {1 2}; set r [list {*}${o p} z]}
proc e2 {} {set {o p} {1 2}; set r [list {*}${o p} z]; list $r [concat {*}${o p}]}
proc h {} {set a(3) 1; set r [string length $a([expr {1 + 2}])]}
proc h2 {} {set {a(x])} 1; set r [string length $a(x\])]}
proc h3 {} {set {o p} 1; set k x; set {a(1 x)} qq; set r [string length $a(${o p} $k)]}
proc j {} {set {o p} abc; if {[string length ${o p}] == 3} {return y}}
proc j2 {} {set {o p} abc; set x "[string length ${o p}]-[string index ${o p} 1]"}
foreach p {a b c d e e2 h h2 h3 j j2} {puts "$p [catch $p m]:$m"}
"#;
    let expected = concat!(
        "a 0:1 1\n",
        "b 0:1\n",
        "c 0:2\n",
        "d 0:12x 0 2\n",
        "e 0:1 2 z\n",
        "e2 0:{1 2 z} {1 2}\n",
        "h 0:1\n",
        "h2 0:1\n",
        "h3 0:2\n",
        "j 0:y\n",
        "j2 0:3-b\n",
    );
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn a_quote_inside_a_word_hides_no_separator() {
    let script = r#"proc id x {set x}
proc a {} {set r [string length $"a; string length zz]}
proc b {} {id [id x"a; id z]}
proc c {} {set r [string length "a[string length "x;y"];"]}
proc d {} {set {o;p} v; set r [string length ${o;p}]}
proc e {} {catch {id x"a; id z} m; set m}
foreach p {a b c d e} {puts "$p [catch $p m]:$m"}
"#;
    let expected = concat!("a 0:2\n", "b 0:z\n", "c 0:3\n", "d 0:1\n", "e 0:z\n",);
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn an_escape_after_a_dollar_is_decoded_wherever_the_word_is() {
    let script = r#"proc id x {set x}
proc a {} {id $\{a}
proc b {} {id [id $\"a]}
proc c {} {set r $\{a}
proc d {} {id [id "$\t"]}
proc e {} {set r "$\n|"}
puts [list [a] [b] [c] [d] [e]]
"#;
    let expected = concat!("\\$\\{a {$\"a} \\$\\{a {$\t} {$\n", "|}\n",);
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn an_escape_in_a_word_whose_dollar_starts_no_name_is_decoded() {
    let script = r#"proc id x {set x}
proc a {} {id "$ \{a"}
proc b {} {id [id $-\"a]}
proc c {} {set r "$)\t|"}
proc d {} {id [id "$%\t|"]}
proc e {} {set k($-\}) v; array names k}
proc f {} {set n(1) x; id "$,\t$n(1)"}
puts [list [a] [b] [c] [d] [e] [f]]
"#;
    let expected = "\\$\\ \\{a {$-\"a} {$)\t|} {$%\t|} {\\$-\\}} {$,\tx}\n";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

/// An escaped blank after a substitution is part of the word, and an escaped
/// newline ends it (#3481).
#[test]
fn an_escaped_blank_after_a_nested_substitution_stays_in_the_word() {
    let script = r"proc id x {set x}
proc f args {list [llength $args] $args}
set q Q
puts [f [id a]\ y]
puts [f [id a]$q\ y z]
puts [f [id a]\
 y]
proc p {q} {list [f [id a]\ y $q] [f [id a]\[\ y] [f [id a]\\ y]}
puts [p Q]
";
    let expected = "1 {{a y}}\n2 {{aQ y} z}\n2 {a y}\n{2 {{a y} Q}} {1 {{a[ y}}} {2 {a\\\\ y}}\n";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn adjacent_substitutions_in_a_nested_command_stay_one_word() {
    let script = r"proc id x {set x}
proc a {} {set r [[id string][id {}] length abc]}
proc b {} {id [id [id a][id b]]}
proc c {} {switch -- [id a][id b] {ab {return y} default {return n}}}
proc d {} {set {o p} v; list [catch {id [id x]${o p}} m] $m}
proc e {} {set o v; set e [catch {id a${o}} m]; list $e $m}
puts [list [a] [b] [c] [d] [e]]
";
    let expected = "3 ab y {0 xv} {0 av}\n";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn a_switch_subject_with_a_computed_element_is_read() {
    let script = r#"proc id x {set x}
proc a {} {set i 1; set a(1) x; switch -- $a($i) {x {return x} default {return none}}}
proc b {} {set i 1; set a(1) x; switch -- "$a($i)z" {xz {return x} default {return none}}}
proc c {} {set a(1) x; switch -- $a([id 1]) {x {return x} default {return none}}}
proc d {} {set {o p} v; switch -- $a(${o p}) {x {return x} default {return none}}}
puts [list [a] [b] [c] [catch d m] $m]
"#;
    let expected = "x x x 1 {can't read \"a(v)\": no such variable}\n";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn a_switch_evaluates_its_subject_once() {
    let script = r"proc id x {set x}
proc a {} {set n 0; switch -- [incr n] 5 {return five} 2 {return two} 1 {return one}}
proc b {} {set n 0; switch -- x[incr n] x5 {return five} x2 {return two} x1 {return one}}
proc c {} {switch -- [error boo] {default {return ran}}}
proc d {} {set n 0; switch -- [incr n] {default {}}; set n}
proc e {} {foreach i {1 2} {switch -- [break] {default {return bad}}}; return ok}
puts [list [a] [b] [catch c m] $m [d] [e]]
";
    let expected = "one one 1 boo 1 ok\n";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn an_element_keyed_by_an_element_is_read() {
    let script = r"proc id x {set x}
proc a {} {set a(x) 1; set b(1) hit; switch -- $b($a(x)) {hit {return y} default {return none}}}
proc b {} {set a(x) 1; set b(1) hit; set r $b($a(x)); list $r [id $b($a(x))] [string length $b($a(x))]}
puts [list [a] [b]]
";
    let expected = "y {hit hit 3}\n";
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

#[test]
fn a_replayed_command_keeps_its_last_brace() {
    let script = r"proc p {} {
    set o v
    rename set set_
    proc set args {uplevel 1 [linsert $args 0 set_]}
    set r a${o}
    rename set {}
    rename set_ set
    set r
}
puts [catch p m]:$m
proc r {} {set {p q} 1; error a${p q}}
catch r
puts [lindex [split $errorInfo \n] 2]
";
    let expected = concat!("0:av\n", "\"error a${p q}\"\n",);
    assert_releases(
        &["8.4", "8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}

/// `try` compiled where it stands: every completion code to its handler, a
/// handler or `finally` that fails in its turn, and loop control through it.
#[test]
fn a_compiled_try_settles_each_completion() {
    let script = r#"proc note {args} {puts $args; return $args}
proc show {name args} {
    set code [catch {uplevel 1 [list $name {*}$args]} m o]
    if {[dict exists $o -during]} {set m [list $m [dict get $o -during -code]]}
    puts [list $name {*}$args $code $m]
}
proc complete {how} {
    try {
        switch $how {
            error {error boom} trap {throw {A B C} thrown} return {return -code return r}
            seven {return -level 0 -code 7 s} default {note body}
        }
    } trap {A B} {m o} {
        note trap $m [dict get $o -errorcode]
    } on error m {
        note error $m
    } on 7 {} - on 8 m {
        note seven [info exists m]
    } on return {r o} {
        note return $r [dict get $o -level]
    } finally {
        note finally
    }
}
foreach how {ok error trap return seven} {show complete $how}
proc unmatched {} {try {error a} on break {} {note no} on ok {} {note no}}
proc raises {} {try {error a} on error {} {error b}}
proc finally_raises {} {try {return kept} finally {error c}}
proc handler_and_finally {} {try {error a} on error {} {error b} finally {error c}}
proc finally_returns {} {try {error a} finally {return over}}
proc nested {} {
    try {
        try {error in} finally {note inner}
    } on error m {return "out $m"}
}
proc value {} {set r [try {note v} on ok x {list <$x>} finally {note f}]; return $r!}
proc loops {} {
    foreach i {1 2 3 4} {
        try {if {$i == 2} continue; if {$i == 3} {error x}; note $i} on error {} break finally {note f$i}
    }
    return $i
}
proc renamed {} {
    rename note was; proc note args {error gone}
    try {note 1} on error m {set m} finally {rename note {}; rename was note}
}
foreach name {unmatched raises finally_raises handler_and_finally finally_returns nested value loops renamed} {show $name}
"#;
    let expected = "\
body
finally
complete ok 0 body
error boom
finally
complete error 0 {error boom}
trap thrown {A B C}
finally
complete trap 0 {trap thrown {A B C}}
return r 2
finally
complete return 0 {return r 2}
seven 0
finally
complete seven 0 {seven 0}
unmatched 1 a
raises 1 {b 1}
finally_raises 1 {c 0}
handler_and_finally 1 {c 1}
finally_returns 0 over
inner
nested 0 {out in}
v
f
value 0 <v>!
1
f1
f2
f3
loops 0 3
renamed 0 gone
";
    assert_releases(&["8.6", "9.0", "9.1"], script, false, (expected, "", 0));
}

/// `-code return` completes normally one level further out.
#[test]
fn a_return_of_return_counts_a_level() {
    let script = "proc p {args} {catch {return {*}$args r} m o; dict get $o -level}\n\
                  puts [list [p -code return] [p -code 2 -level 0] [p -code return -level 3]]\n\
                  proc inner {} {return -code return r}\n\
                  proc outer {} {inner; return not}\n\
                  puts [outer]\n";
    let releases = ["8.5", "8.6", "9.0", "9.1"];
    assert_releases(&releases, script, false, ("2 1 4\nr\n", "", 0));
}

/// Nothing inside `${…}` substitutes, the index of an element included.
#[test]
fn a_braced_element_keeps_its_index_as_written() {
    let script = r#"proc t {body} {
    proc p {} "set i b; set a(b) 3; set {a(\$i)} 7; set {a(\\t)} 8; set {a(\[x])} 9; set c(7) seven; $body"
    if {[catch p r]} {set r "error $r"}
    puts $r
}
t {set r ${a($i)}}
t {list ${a($i)} $a($i) $a(b)}
t {return "<${a($i)}|${a([x])}|${a(\t)}>"}
t {expr {${a($i)} + $a($i)}}
t {set n 1; incr n ${a($i)}}
t {return $c(${a($i)})}
t {string length "[list ${a($i)} z]$i"}
t {if {${a($i)} > 5} {list big} else {list small}}
t {unset {a($i)}; set r ${a($i)}}
t {set a(\t) tab; return $a(\t)}
set i b; set a(b) 3; set {a($i)} 7
puts ${a($i)}$a($i)
"#;
    let expected = "\
7
7 3 3
<7|9|8>
10
8
seven
4
big
error can't read \"a($i)\": no such element in array
tab
73
";
    let releases = ["8.4", "8.5", "8.6", "9.0", "9.1"];
    assert_releases(&releases, script, false, (expected, "", 0));
}

/// A `return` in the body still writes the dictionary back.
#[test]
fn a_dict_update_body_may_return_before_its_end() {
    let script = "proc p {} {global d; dict update d k k {set k 35; return z; set k 6}}\n\
                  set d {k 1 o 2}\nputs [catch p m]:$m:$d\n";
    let expected = ("0:z:k 35 o 2\n", "", 0);
    assert_releases(&["8.5", "8.6", "9.0", "9.1"], script, false, expected);
}

/// An integer to the first power is the operand as it is spelt (#3323).
#[test]
fn an_integer_to_the_first_power_keeps_its_spelling() {
    let script = r#"
proc c {e} {catch [list uplevel #0 [list expr $e]] m; return $m}
set a 0x10; set o 1
puts [list [c {010 ** 1}] [c {$a ** $o}] [c {$a ** 01}] [c {" 5 " ** 1}] [c {1.50 ** 1}] [c {0x10 ** 1.0}] [c {-0x10 ** 1}] [c {0x10 ** 1 ** 1}] [c {0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF ** 1}]]
proc p {a} {expr {$a ** 1}}
puts [list [p 0x10] [p " 7"] [p 1e2] [::tcl::mathop::** 0x10 1] [::tcl::mathop::** 0x10]]
proc q {} {set a 0x10; incr n [expr {$a ** 1}]; set b [expr {$a ** 1}]; return $n,$b}
puts [q]
"#;
    let expected = "\
010 0x10 0x10 { 5 } 1.5 16.0 -16 0x10 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF
0x10 { 7} 100.0 0x10 0x10
16,0x10
";
    let releases = ["8.5", "8.6", "9.0", "9.1"];
    assert_releases(&releases, script, false, (expected, "", 0));
}

/// In 8.4 a `continue` in the step of a `for` leaves the loop around it too
/// (#3461).
#[test]
fn a_continue_in_a_for_step_continues_the_outer_loop_from_8_5() {
    let script = r#"
proc t {s} {proc p {} $s; puts [list [catch p m] $m]}
set loops {foreach o {1 2} {for {set i 0} {$i < 3} {incr i; STEP} {lappend r $o$i}}}
foreach step {continue {eval continue} {foreach q 1 continue} break {catch continue c; lappend r c$c}} {
    t "set r {}; [string map [list STEP $step] $loops]; return \$r"
}
"#;
    let inner = "0 {10 11 12 20 21 22}\n0 {10 20}\n0 {10 c 11 c 12 c 20 c 21 c 22 c}\n";
    let escaped = "1 {invoked \"continue\" outside of a loop}\n";
    let old = format!("{escaped}{escaped}{inner}");
    assert_releases(&["8.4"], script, false, (&old, "", 0));
    let new = format!("0 {{10 20}}\n0 {{10 20}}\n{inner}");
    let releases = ["8.5", "8.6", "9.0", "9.1"];
    assert_releases(&releases, script, false, (&new, "", 0));
}

/// Two operands without an operator are an error, and neither is run (#3396).
#[test]
fn an_expression_of_adjacent_operands_is_an_error() {
    let script = r#"
proc id x {puts "id $x"; return $x}
set v 1
foreach e {{[id 1][id 2]} {$::v[id 1]} {1[id 2]} {[id 1]2} {1 + [id 2][id 3]} {-[id 1][id 2]} {[id 1]
[id 2]}} {
    proc a {} "expr {$e}"
    proc b {} "if {$e} {return y}"
    foreach p {a b} {puts [catch $p m]:[string range $m 0 15]}
}
"#;
    let old = "1:syntax error in \n".repeat(14);
    assert_releases(&["8.4"], script, false, (&old, "", 0));
    let new = "1:missing operator\n".repeat(14);
    let releases = ["8.5", "8.6", "9.0", "9.1"];
    assert_releases(&releases, script, false, (&new, "", 0));
}

/// An escaped blank before the `]` is part of the last word (#3505).
#[test]
fn an_escaped_blank_ends_a_nested_command() {
    let script = r#"
proc id x {return $x}
proc p {} {
    set v V; set {o p} O; set a(k) K
    puts <[id b\ ]><[id $v\ ]><[id ${o p}\ ]><[id $a(k)\ ]><[id [id c]\ ]><[id \ ]>
    puts <[id b\  ]><[id b\\ ]><[id "q\ "]><[join {a b} \	]>
    if {[id b\ ] eq "b "} {puts [llength [split "a b c" \ ]]}
}
p
"#;
    let expected = "<b ><V ><O ><K ><c >< >\n<b ><b\\><q ><a\tb>\n3\n";
    let releases = ["8.4", "8.5", "8.6", "9.0", "9.1"];
    assert_releases(&releases, script, false, (expected, "", 0));
}

/// tclsh seeds `rand()` from the clock, so two runs draw different numbers;
/// `srand` still fixes the stream.
#[test]
fn rand_starts_at_a_number_of_its_own() {
    let draw = |script: &str| {
        let path = std::env::temp_dir().join(format!(
            "tclvm-rand-{}-{}.tcl",
            std::process::id(),
            script.len()
        ));
        std::fs::write(&path, script).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_tclvm"))
            .arg(&path)
            .output()
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(output.status.success());
        output.stdout
    };
    let free = "puts [expr {rand()}]";
    assert_ne!(draw(free), draw(free));
    let fixed = "puts [expr {srand(1)}]";
    assert_eq!(draw(fixed), draw(fixed));
}

/// A quote of an unbraced condition stays a quote before a hex digit, which
/// `\x22` would take on 8.4 and 8.5 (#3482).
#[test]
fn a_quote_in_an_unbraced_condition_is_followed_by_a_hex_digit() {
    let script = r#"
proc p {t} {if $t=="b" {return y}; return n}
proc q {t} {while $t=="0ab" {return y}; return n}
puts [p {"b"}][p {"c"}][q {"0ab"}][q 1]
"#;
    let releases = ["8.4", "8.5", "8.6", "9.0", "9.1"];
    assert_releases(&releases, script, false, ("ynyn\n", "", 0));
}

/// The script library's procedures exist without a library on disk, load on
/// their first call, and complete as if called directly (#3483).
#[test]
fn the_librarys_procedures_load_on_their_first_call() {
    let parray = r"
array set a {x 1 longer 2 {b c} 3}
puts <[info commands parray]>
parray a
parray a l*
puts <[info commands parray]>
proc p {} {parray nope}
puts [catch p m]:$m
";
    let expected = concat!(
        "<>\na(b c)    = 3\na(longer) = 2\na(x)      = 1\na(longer) = 2\n",
        "<parray>\n1:\"nope\" isn't an array\n",
    );
    let releases = ["8.4", "8.5", "8.6", "9.0", "9.1"];
    assert_releases(&releases, parray, false, (expected, "", 0));

    let files = r#"
set f [file join [pwd] library-procs.txt]
puts [catch {readFile $f} m]:[string map [list $f F] $m]:[lrange $errorCode 0 1]
puts [catch {writeFile $f "a\nb\nc"} m]:$m
puts [readFile $f]:[string length [readFile $f binary]]
puts [catch {readFile $f bogus} m]:$m:$errorCode
puts [catch {writeFile x} m]:$m:$errorCode
proc first f {foreachLine l $f {if {$l eq "b"} {return got$l}}; return none}
puts [first $f][first $f]
foreachLine l $f {if {$l eq "a"} continue; puts $l; break}
puts [interp eval [interp create] [list readFile $f]]
file delete $f
"#;
    let expected = concat!(
        "1:couldn't open \"F\": no such file or directory:POSIX ENOENT\n0:\n",
        "a\nb\nc:5\n1:bad mode \"bogus\": must be binary or text:TCL LOOKUP MODE bogus\n",
        "1:wrong # args: should be \"writeFile filename ?mode? data\":TCL WRONGARGS\n",
        "gotbgotb\nb\na\nb\nc\n",
    );
    assert_releases(&["9.0", "9.1"], files, false, (expected, "", 0));
    let missing = "puts [catch {readFile x} m]:$m\n";
    let expected = "1:invalid command name \"readFile\"\n";
    assert_releases(&["8.4", "8.6"], missing, false, (expected, "", 0));
}

/// `{$i}` names the variable `$i`, not `i` (#3565).
#[test]
fn a_braced_dollar_name_is_a_name_as_it_stands() {
    let script = r"
proc a {} {set i 1; catch {error x} {$i}; list $i [set {$i}]}
proc b {} {set i 1; catch {error x} {$q(1)}; list $i [set {$q(1)}] [array exists {$q}]}
proc c {} {set i 1; dict set {$i} a 5; list $i [set {$i}]}
puts [a]\n[b]\n[c]
";
    let expected = "1 x\n1 x 1\n1 {a 5}\n";
    assert_releases(
        &["8.5", "8.6", "9.0", "9.1"],
        script,
        false,
        (expected, "", 0),
    );
}
