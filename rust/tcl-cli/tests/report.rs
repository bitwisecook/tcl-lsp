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

//! `tcl report`: the issue report a workspace produces, and its replay.
//!
//! Every run points `XDG_CONFIG_HOME` at a directory of the test's own, so a
//! developer's `config.ini` cannot change what a report records.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};
use tcl_lsp_server::issue_report::bundle_from_markdown;

/// A scratch workspace and configuration home, removed on drop.
struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("tcl-report-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(dir.join("ws")).expect("scratch workspace");
        std::fs::create_dir_all(dir.join("config")).expect("scratch config home");
        let dir = dir.canonicalize().expect("canonical scratch");
        Self { dir }
    }

    fn ws(&self) -> PathBuf {
        self.dir.join("ws")
    }

    fn write(&self, relative: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.dir.join(relative);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("directory");
        std::fs::write(&path, bytes).expect("write");
        path
    }

    fn tcl(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tcl"))
            .current_dir(self.ws())
            .env("HOME", self.dir.join("config"))
            .env("USERPROFILE", self.dir.join("config"))
            .env("XDG_CONFIG_HOME", self.dir.join("config"))
            .env("TCL_LSP_INDEX_CACHE_DIR", self.dir.join("indexes"))
            .env_remove("TCL_LSP_INDEX_CACHE_DISABLE")
            .env_remove("TCLLIBPATH")
            .args(args)
            .output()
            .expect("spawn tcl")
    }

    /// `tcl report ARGS -o report.md`: the report's text and bundle.
    fn report(&self, args: &[&str]) -> (String, Value) {
        let out = self.dir.join("report.md");
        let mut all = vec!["report"];
        all.extend_from_slice(args);
        all.extend_from_slice(&["-o", out.to_str().expect("utf-8 path")]);
        let run = self.tcl(&all);
        assert!(
            run.status.success(),
            "tcl {all:?}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        let text = std::fs::read_to_string(&out).expect("the report");
        let bundle = bundle_from_markdown(&text).expect("a bundle");
        (text, bundle)
    }

    /// `tcl report --replay` of the last report: its exit code and output.
    fn replay(&self, report: &Path) -> (i32, String) {
        let run = self.tcl(&["report", "--replay", report.to_str().expect("utf-8 path")]);
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(
            run.status.code().is_some_and(|c| c <= 1),
            "replay failed: {stderr}"
        );
        (
            run.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&run.stdout).into_owned(),
        )
    }

    fn assert_replays(&self) {
        let (code, out) = self.replay(&self.dir.join("report.md"));
        assert_eq!((code, out.as_str()), (0, "no differences\n"), "{out}");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn edges(bundle: &Value) -> &[Value] {
    bundle["loadTree"]["edges"].as_array().expect("edges")
}

fn node<'a>(bundle: &'a Value, edge: &Value) -> &'a Value {
    let id = edge["to"].as_u64().expect("an edge to a node");
    &bundle["loadTree"]["nodes"][usize::try_from(id).expect("an index")]
}

/// The edge `cause` makes for the word written as `written`.
fn edge<'a>(bundle: &'a Value, cause: &str, written: &str) -> &'a Value {
    edges(bundle)
        .iter()
        .find(|e| e["cause"] == cause && e["written"] == written)
        .unwrap_or_else(|| panic!("no {cause} edge for {written}: {:#?}", edges(bundle)))
}

const HERE: &str = "[file dirname [info script]]";

/// A workspace whose `main.tcl` reaches every kind of edge.
fn every_edge(scratch: &Scratch) {
    let main = format!(
        "lappend auto_path [file join {HERE} pkgs] [file join {HERE} auto]\n\
         ::tcl::tm::path add [file join {HERE} modules]\n\
         source [file join {HERE} lib util.tcl]\n\
         package require greeter 1.0\n\
         package require text::fmt\n\
         package require Tcl 8.6\n\
         package require old 2\n\
         package require nosuchpkg\n\
         source $::env(EXTRA)\n\
         source [file join {HERE} .. outside other.tcl]\n\
         helper_from_index\n\
         namespace import ::shapes::*\n\
         load [file join {HERE} bin libfast.so]\n\
         proc main {{}} {{\n    util::shout [greeter::hello world]\n}}\n\
         main\n\
         tools::stamp\n"
    );
    scratch.write("ws/main.tcl", main);
    scratch.write(
        "ws/lib/util.tcl",
        format!(
            "namespace eval util {{}}\n\
             proc util::shout {{s}} {{ return [string toupper $s] }}\n\
             source [file join {HERE} .. main.tcl]\n"
        ),
    );
    scratch.write(
        "ws/pkgs/greeter/pkgIndex.tcl",
        "package ifneeded greeter 1.2 [list source [file join $dir greeter.tcl]]\n",
    );
    scratch.write(
        "ws/pkgs/greeter/greeter.tcl",
        "package provide greeter 1.2\nnamespace eval greeter {}\n\
         proc greeter::hello {who} { return \"hello $who\" }\n",
    );
    scratch.write(
        "ws/pkgs/old/pkgIndex.tcl",
        "package ifneeded old 1.0 [list source [file join $dir old.tcl]]\n",
    );
    scratch.write("ws/pkgs/old/old.tcl", "package provide old 1.0\n");
    scratch.write(
        "ws/modules/text/fmt-0.3.tm",
        "package provide text::fmt 0.3\nnamespace eval text::fmt {}\n\
         proc text::fmt::pad {s} { return \" $s \" }\n",
    );
    scratch.write(
        "ws/auto/helpers.tcl",
        "proc helper_from_index {} { return 42 }\n",
    );
    scratch.write(
        "ws/auto/shapes.tcl",
        "namespace eval shapes { namespace export circle }\n\
         proc shapes::circle {r} { expr {3.14159 * $r * $r} }\n",
    );
    scratch.write(
        "ws/auto/tclIndex",
        "# Tcl autoload index file, version 2.0\n\
         set auto_index(helper_from_index) [list source [file join $dir helpers.tcl]]\n\
         set auto_index(::shapes::circle) [list source [file join $dir shapes.tcl]]\n",
    );
    scratch.write("ws/bin/libfast.so", b"\x7fELF\x02\x01");
    scratch.write(
        "ws/extra/tools.tcl",
        "namespace eval tools {}\nproc tools::stamp {} { return now }\n",
    );
    scratch.write("outside/other.tcl", "proc other {} {}\n");
    scratch.write(
        "ws/unrelated.tcl",
        "proc unrelated {} { return secret-ish }\n",
    );
}

/// Each way `package require` resolves: an index file, a module, the
/// interpreter, a version conflict, and nothing at all.
fn assert_package_edges(bundle: &Value) {
    let greeter = edge(bundle, "packageRequire", "greeter");
    assert_eq!(greeter["outcome"], "read");
    assert_eq!(greeter["package"]["requested"], "1.0");
    assert_eq!(greeter["package"]["version"], "1.2");
    assert_eq!(greeter["package"]["resolution"], "pkgIndex");
    assert_eq!(
        greeter["package"]["declaredBy"],
        "pkgs/greeter/pkgIndex.tcl"
    );
    assert_eq!(node(bundle, greeter)["path"], "pkgs/greeter/greeter.tcl");

    let module = edge(bundle, "packageRequire", "text::fmt");
    assert_eq!(module["package"]["resolution"], "module");
    assert_eq!(module["package"]["version"], "0.3");
    assert_eq!(node(bundle, module)["path"], "modules/text/fmt-0.3.tm");

    let core = edge(bundle, "packageRequire", "Tcl");
    assert_eq!(core["outcome"], "provided");
    assert_eq!(core["package"]["resolution"], "interpreter");

    let old = edge(bundle, "packageRequire", "old");
    assert_eq!(
        (&old["outcome"], &old["reason"]),
        (&"unresolved".into(), &"versionConflict".into())
    );
    assert_eq!(old["detail"], "available: 1.0");
    let missing = edge(bundle, "packageRequire", "nosuchpkg");
    assert_eq!(missing["reason"], "packageNotFound");
}

#[test]
fn replay_keeps_the_identity_of_an_outside_autoload_target() {
    const INDEX: &str = "# Tcl autoload index file, version 2.0\n";
    let scratch = Scratch::new("outside-autoload");
    let outside = scratch.dir.join("outside");
    scratch.write(
        "outside/tclIndex",
        format!(
            "{INDEX}set auto_index(external_probe) [list source [file join $dir external.tcl]]\n"
        ),
    );
    scratch.write("outside/external.tcl", "proc external_probe {} {}\n");
    scratch.write(
        "ws/main.tcl",
        format!(
            "lappend auto_path {{{}}}\nexternal_probe\n",
            outside.display()
        ),
    );
    let (_, bundle) = scratch.report(&["main.tcl", "--root", "."]);
    let external = edge(&bundle, "autoLoad", "external_probe");
    assert_eq!(external["reason"], "outsideWorkspace");
    let index = external["tclIndex"].as_str().expect("autoload index");
    assert!(
        !Path::new(index).is_absolute(),
        "absolute autoload index: {index}"
    );
    assert!(index.starts_with("[external]/"), "{index}");
    assert!(
        bundle["loadTree"]["nodes"][0]["text"]
            .as_str()
            .expect("recorded source")
            .contains(outside.to_str().expect("UTF-8 fixture path"))
    );
    scratch.assert_replays();
    assert_eq!(external["target"], "external.tcl");
    assert_eq!(external["targetBase"], "tclIndex");
    assert_eq!(
        bundle["loadTree"]["nodes"].as_array().expect("nodes").len(),
        1
    );

    scratch.write(
        "outside/alternate/external.tcl",
        "proc external_probe {} {}\n",
    );
    scratch.write(
        "outside/tclIndex",
        format!("{INDEX}set auto_index(external_probe) [list source [file join $dir alternate external.tcl]]\n"),
    );
    let (code, diff) = scratch.replay(&scratch.dir.join("report.md"));
    assert_eq!(code, 1, "{diff}");
    assert!(
        diff.contains("\"target\": \"alternate/external.tcl\""),
        "{diff}"
    );
}

/// Every string the redactor rewrites, with the key that holds it; verbatim
/// source (`text`, `written`) is skipped.
fn rewritten_strings<'a>(value: &'a Value, key: &str, out: &mut Vec<&'a str>) {
    match value {
        Value::String(text) if !matches!(key, "text" | "written") => out.push(text),
        Value::Array(items) => items
            .iter()
            .for_each(|item| rewritten_strings(item, key, out)),
        Value::Object(map) => map
            .iter()
            .for_each(|(key, item)| rewritten_strings(item, key, out)),
        _ => {}
    }
}

/// A definition and its references in a file outside the workspace and home
/// keep no absolute path: they are named under the number of the directory
/// that holds them, the one their autoload index is named under (#3059). The
/// hover, which would quote the file's comments, is left out (#3135).
#[test]
fn outside_definitions_and_references_are_named_by_number() {
    let scratch = Scratch::new("outside-definition");
    let outside = scratch.dir.join("outside");
    scratch.write(
        "outside/tclIndex",
        "# Tcl autoload index file, version 2.0\n\
         set auto_index(external_probe) [list source [file join $dir external.tcl]]\n",
    );
    scratch.write(
        "outside/external.tcl",
        "# external_probe: reads the private notes of customer-a\nproc external_probe {} {}\n",
    );
    scratch.write(
        "ws/main.tcl",
        format!(
            "lappend auto_path {{{}}}\nexternal_probe\n",
            outside.display()
        ),
    );
    let (text, bundle) = scratch.report(&["main.tcl:2:1", "--root", "."]);
    let outside = outside.to_str().expect("UTF-8 fixture path");

    let mut strings = Vec::new();
    rewritten_strings(&bundle, "", &mut strings);
    let leaked: Vec<_> = strings
        .iter()
        .filter(|s| s.contains(outside) || s.contains("file://"))
        .collect();
    assert!(leaked.is_empty(), "{leaked:?}");
    assert!(!text.contains(&format!("file://{outside}")), "{text}");

    let index = edge(&bundle, "autoLoad", "external_probe")["tclIndex"]
        .as_str()
        .expect("autoload index");
    assert_eq!(index, "[external]/1/tclIndex");
    let expected = "[external]/1/external.tcl";
    let outputs = &bundle["outputs"];
    let definitions = match &outputs["definition"] {
        Value::Array(items) => items.clone(),
        single => vec![single.clone()],
    };
    assert!(
        definitions.iter().any(|d| d["uri"] == expected),
        "{expected}: {outputs:#}"
    );
    assert!(
        outputs["references"]
            .as_array()
            .expect("references")
            .iter()
            .any(|r| r["uri"] == expected),
        "{expected}: {outputs:#}"
    );
    assert_eq!(outputs["hover"], json!({ "omitted": "outsideWorkspace" }));
    assert!(!text.contains("customer-a"), "{text}");
    scratch.assert_replays();
}

/// A definition in the workspace keeps its hover, comments included.
#[test]
fn a_workspace_definition_keeps_its_hover() {
    let scratch = Scratch::new("inside-hover");
    scratch.write(
        "ws/main.tcl",
        "# greets the reader\nproc hello {} {}\nhello\n",
    );
    let (_, bundle) = scratch.report(&["main.tcl:3:1", "--root", "."]);
    let hover = bundle["outputs"]["hover"].to_string();
    assert!(hover.contains("greets the reader"), "{hover}");
}

/// A script that names its own workspace by an absolute path replays: the
/// replay shows the files where they stood (#3136).
#[test]
fn a_workspace_named_by_absolute_paths_replays_3136() {
    let scratch = Scratch::new("absolute-inside");
    let ws = scratch.ws();
    scratch.write("ws/vendor/src.tcl", "proc srcproc {} {return 1}\n");
    scratch.write(
        "ws/main.tcl",
        format!("source {}/vendor/src.tcl; srcproc\n", ws.display()),
    );
    let column = ws.display().to_string().len() + "source /vendor/src.tcl; s".len();
    scratch.report(&[&format!("main.tcl:1:{column}"), "--root", "."]);
    scratch.assert_replays();

    scratch.write(
        "ws/auto/tclIndex",
        "# Tcl autoload index file, version 2.0\n\
         set auto_index(probe) [list source [file join $dir probe.tcl]]\n",
    );
    scratch.write("ws/auto/probe.tcl", "proc probe {} {}\n");
    scratch.write(
        "ws/main.tcl",
        format!("lappend auto_path {}/auto\nprobe\n", ws.display()),
    );
    scratch.report(&["main.tcl:2:1", "--root", "."]);
    scratch.assert_replays();
}

/// A path that led out of the workspace and leads nowhere in the replay is
/// named, not reported as a difference (#3136).
#[test]
fn a_replay_that_cannot_reach_an_outside_file_says_so_3136() {
    let scratch = Scratch::new("relative-outside");
    scratch.write(
        "ext/lib/tclIndex",
        "# Tcl autoload index file, version 2.0\n\
         set auto_index(outproc) [list source [file join $dir out.tcl]]\n",
    );
    scratch.write("ext/lib/out.tcl", "proc outproc {} {return 1}\n");
    scratch.write("ws/main.tcl", "lappend auto_path ../ext/lib\noutproc\n");
    let (_, bundle) = scratch.report(&["main.tcl:2:2", "--root", "."]);
    let outside = edge(&bundle, "autoLoad", "outproc");
    assert_eq!(outside["reason"], "outsideWorkspace");
    let not_compared = |word: &str| {
        format!("no differences\nnot compared, outside the workspace and not found here: {word}\n")
    };
    let replay = scratch.replay(&scratch.dir.join("report.md"));
    assert_eq!(replay, (0, not_compared("outproc")));

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(scratch.dir.join("ext"), scratch.ws().join("link"))
            .expect("a link out of the workspace");
        scratch.write("ws/main.tcl", "source link/lib/out.tcl\noutproc\n");
        scratch.report(&["main.tcl:2:2", "--root", "."]);
        let replay = scratch.replay(&scratch.dir.join("report.md"));
        assert_eq!(replay, (0, not_compared("link/lib/out.tcl, outproc")));
    }
}

/// A `source` of an absolute path outside the workspace names the same file
/// from any replay root.
#[test]
fn replay_keeps_the_identity_of_an_absolute_outside_source() {
    let scratch = Scratch::new("outside-source");
    let target = scratch.write("outside/external.tcl", "proc external_probe {} {}\n");
    let written = target.display().to_string();
    scratch.write("ws/main.tcl", format!("source {written}\nexternal_probe\n"));
    let (_, bundle) = scratch.report(&["main.tcl", "--root", "."]);
    let external = edge(&bundle, "source", &written);
    assert_eq!(external["reason"], "outsideWorkspace");
    assert_eq!(external["targetBase"], "written");
    scratch.assert_replays();
}

#[test]
fn every_edge_of_the_load_tree_is_recorded_and_replays() {
    let scratch = Scratch::new("edges");
    every_edge(&scratch);
    let (text, bundle) = scratch.report(&["main.tcl", "--root", "."]);

    let util = edge(
        &bundle,
        "source",
        &format!("[file join {HERE} lib util.tcl]"),
    );
    assert_eq!(util["outcome"], "read");
    assert_eq!(node(&bundle, util)["path"], "lib/util.tcl");
    assert_eq!(util["site"]["line"], 3);
    assert_eq!(util["site"]["column"], 8);
    let cycle = edge(
        &bundle,
        "source",
        &format!("[file join {HERE} .. main.tcl]"),
    );
    assert_eq!(
        (&cycle["outcome"], &cycle["repeat"]),
        (&"alreadyLoaded".into(), &"cycle".into())
    );
    assert_eq!(node(&bundle, cycle)["path"], "main.tcl");

    assert_package_edges(&bundle);

    assert_eq!(
        edge(&bundle, "source", "${::env(EXTRA)}")["reason"],
        "dynamicPath"
    );
    let outside = edge(
        &bundle,
        "source",
        &format!("[file join {HERE} .. outside other.tcl]"),
    );
    assert_eq!(outside["reason"], "outsideWorkspace");
    assert_eq!(outside["target"], "../outside/other.tcl");

    let auto = edge(&bundle, "autoLoad", "helper_from_index");
    assert_eq!(auto["tclIndex"], "auto/tclIndex");
    assert_eq!(node(&bundle, auto)["path"], "auto/helpers.tcl");

    let import = edge(&bundle, "namespaceImport", "::shapes::*");
    assert_eq!(import["command"], "::shapes::circle");
    assert_eq!(node(&bundle, import)["path"], "auto/shapes.tcl");

    let binary = edge(
        &bundle,
        "load",
        &format!("[file join {HERE} bin libfast.so]"),
    );
    assert_eq!(binary["outcome"], "listed");
    assert_eq!(node(&bundle, binary)["kind"], "binary");
    assert!(node(&bundle, binary).get("text").is_none());

    let scanned = edge(&bundle, "workspaceScan", "tools::stamp");
    assert_eq!(node(&bundle, scanned)["path"], "extra/tools.tcl");

    let index_files: Vec<&Value> = bundle["loadTree"]["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .filter(|n| n["kind"] == "index")
        .map(|n| &n["path"])
        .collect();
    assert_eq!(
        index_files,
        [
            "pkgs/greeter/pkgIndex.tcl",
            "pkgs/old/pkgIndex.tcl",
            "auto/tclIndex"
        ]
    );

    assert!(text.contains("## Load tree"), "{text}");
    assert!(
        text.contains("→ main.tcl (already loaded: cycle)"),
        "the tree marks the cycle: {text}"
    );
    assert!(
        !text.contains("unrelated"),
        "a file off the load tree is not carried"
    );
    assert!(
        !text.contains(scratch.dir.to_str().expect("utf-8")),
        "no absolute path of the workspace survives"
    );
    scratch.assert_replays();
}

#[test]
fn a_manifest_entry_that_climbs_out_of_the_workspace_is_not_read() {
    let scratch = Scratch::new("escape");
    scratch.write(
        "ws/main.tcl",
        format!("lappend auto_path [file join {HERE} pkgs]\npackage require esc\n"),
    );
    scratch.write(
        "ws/pkgs/esc/tclpkg.tcl",
        "package esc\nversion 1.0\nentry ../../../outside/escape.tcl\n",
    );
    scratch.write("outside/escape.tcl", "proc escaped {} { return private }\n");
    let (text, bundle) = scratch.report(&["main.tcl", "--root", "."]);

    let escape = edge(&bundle, "packageRequire", "esc");
    assert_eq!(
        (&escape["reason"], &escape["target"]),
        (&"outsideWorkspace".into(), &"../outside/escape.tcl".into())
    );
    assert!(!text.contains("return private"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_symlink_out_of_the_workspace_is_not_read() {
    let scratch = Scratch::new("symlink");
    scratch.write(
        "ws/main.tcl",
        format!("source [file join {HERE} linked.tcl]\n"),
    );
    let target = scratch.write("outside/linked.tcl", "proc linked {} { return private }\n");
    std::os::unix::fs::symlink(target, scratch.ws().join("linked.tcl")).expect("symlink");
    let (text, bundle) = scratch.report(&["main.tcl", "--root", "."]);

    let linked = edge(&bundle, "source", &format!("[file join {HERE} linked.tcl]"));
    assert_eq!(linked["reason"], "outsideWorkspace");
    assert!(!text.contains("return private"), "{text}");
}

#[test]
fn a_report_that_no_longer_matches_shows_the_difference() {
    let scratch = Scratch::new("drift");
    scratch.write("ws/main.tcl", "source $path\n");
    let (_, mut bundle) = scratch.report(&["main.tcl", "--root", "."]);
    assert!(
        !bundle["outputs"]["diagnostics"]
            .as_array()
            .expect("diagnostics")
            .is_empty(),
        "a dynamic source is diagnosed"
    );
    bundle["outputs"]["diagnostics"] = Value::Array(Vec::new());
    let edited = scratch.write("edited.json", bundle.to_string());
    let (code, out) = scratch.replay(&edited);
    assert_eq!(code, 1, "{out}");
    assert!(out.starts_with("--- "), "{out}");
    assert!(out.contains("+++ replay"), "{out}");
    assert!(
        out.lines()
            .any(|l| l.starts_with('+') && l.contains("\"code\"")),
        "{out}"
    );
}

#[test]
fn a_file_nothing_names_a_dialect_for_takes_the_default() {
    let scratch = Scratch::new("default");
    scratch.write("ws/plain.tcl", "puts hello\n");
    let (text, bundle) = scratch.report(&["plain.tcl", "--root", "."]);
    let dialect = &bundle["environment"]["dialect"];
    assert_eq!(dialect["tier"], "default", "{dialect:#}");
    let checked: Vec<&Value> = dialect["checked"]
        .as_array()
        .expect("checked")
        .iter()
        .map(|step| &step["tier"])
        .collect();
    assert_eq!(checked.first().copied(), Some(&"document".into()));
    assert_eq!(checked.last().copied(), Some(&"default".into()));
    assert!(text.contains("chosen by **default**"), "{text}");
    scratch.assert_replays();
}

#[test]
fn a_dialect_directive_is_recorded_as_the_tier_that_chose() {
    let scratch = Scratch::new("directive");
    scratch.write(
        "ws/old.tcl",
        "# tcl-dialect: tcl8.5\nputs [dict create a 1]\n",
    );
    let (_, bundle) = scratch.report(&["old.tcl", "--root", "."]);
    let dialect = &bundle["environment"]["dialect"];
    assert_eq!(dialect["dialect"], "tcl8.5", "{dialect:#}");
    assert_eq!(dialect["tier"], "directive", "{dialect:#}");
    scratch.assert_replays();
}

#[test]
fn a_project_ini_dialect_is_recorded_and_carried() {
    let scratch = Scratch::new("ini");
    scratch.write("ws/.tcl-lsp.ini", "[project]\ndialect = tcl8.4\n");
    scratch.write("ws/main.tcl", "puts hello\n");
    let (_, bundle) = scratch.report(&["main.tcl"]);
    let dialect = &bundle["environment"]["dialect"];
    assert_eq!(
        (&dialect["dialect"], &dialect["tier"]),
        (&"tcl8.4".into(), &"ini".into())
    );
    let files = bundle["settings"]["files"].as_array().expect("files");
    assert!(
        files
            .iter()
            .any(|f| f["layer"] == "project" && f["path"] == ".tcl-lsp.ini"),
        "{files:#?}"
    );
    scratch.assert_replays();
}

#[test]
fn a_user_config_is_carried_without_its_credentials() {
    let scratch = Scratch::new("user-ini");
    scratch.write(
        "config/tcl-lsp/config.ini",
        "[global]\ndialect = tcl9.0\n\n[registry]\napi_token = hunter2\n",
    );
    scratch.write("ws/main.tcl", "puts hello\n");
    let (text, bundle) = scratch.report(&["main.tcl", "--root", "."]);
    assert!(!text.contains("hunter2"), "a credential is redacted");
    assert_eq!(bundle["environment"]["dialect"]["dialect"], "tcl9.0");
    let user = bundle["settings"]["files"]
        .as_array()
        .expect("files")
        .iter()
        .find(|f| f["layer"] == "user")
        .expect("the user config");
    assert!(user.get("path").is_none(), "the user layer names no path");
    assert!(
        user["ini"]
            .as_str()
            .is_some_and(|ini| ini.contains("dialect = tcl9.0")),
        "{user:#}"
    );
    scratch.assert_replays();
}

#[test]
fn a_position_adds_what_the_server_answers_there() {
    let scratch = Scratch::new("position");
    scratch.write(
        "ws/main.tcl",
        "proc greet {who} { return \"hi $who\" }\ngreet world\n",
    );
    let (_, bundle) = scratch.report(&["main.tcl:2:2", "--root", "."]);
    assert_eq!(
        bundle["request"]["position"],
        serde_json::json!({ "line": 1, "character": 1 })
    );
    let outputs = &bundle["outputs"];
    assert!(
        outputs["definition"].is_object() || outputs["definition"].is_array(),
        "{outputs:#}"
    );
    assert!(
        outputs["references"]
            .as_array()
            .is_some_and(|r| r.len() == 2),
        "{outputs:#}"
    );
    assert!(!outputs["hover"].is_null(), "{outputs:#}");
    scratch.assert_replays();
}

#[test]
fn minimise_reports_the_reduced_file_instead() {
    let scratch = Scratch::new("minimise");
    scratch.write(
        "ws/main.tcl",
        "proc a {} { return 1 }\nproc b {} { return 2 }\nset x [a]\nsource $path\nputs [b]\n",
    );
    let (text, bundle) = scratch.report(&["main.tcl", "--root", ".", "--minimize", "W300"]);
    let minimized = &bundle["minimized"];
    assert!(minimized.is_object(), "{bundle:#}");
    assert!(
        minimized.get("source").is_none(),
        "the original text is not carried"
    );
    let main = &bundle["loadTree"]["nodes"][0];
    assert_eq!(main["text"], "source $path\n", "{main:#}");
    assert!(text.contains("## Minimised"), "{text}");

    // One reducer: the server's answer is the `tcl minimize` verb's.
    let verb = scratch.tcl(&["minimize", "main.tcl", "W300", "--no-rename", "--json"]);
    let verb: Value = serde_json::from_slice(&verb.stdout).expect("minimize --json");
    assert_eq!(verb[0]["source"], main["text"], "{verb:#}");
    assert_eq!(verb[0]["reduced_lines"], minimized["reducedLines"]);
    scratch.assert_replays();
}

/// The CLI host diagnoses the file it opens, as an editor does, so the index
/// section says so rather than racing the debounced publish.
#[test]
fn a_file_report_describes_a_diagnosed_revision() {
    let scratch = Scratch::new("diagnosed");
    scratch.write("ws/main.tcl", "puts hello\n");
    let (_, bundle) = scratch.report(&["main.tcl"]);
    assert_eq!(
        bundle["index"]["diagnosticsOrigin"], "liveSession",
        "{bundle:#}"
    );
    assert_eq!(bundle["index"]["restoredDiagnosticsForRevision"], false);
}

#[test]
fn without_a_file_the_report_covers_the_workspace() {
    let scratch = Scratch::new("folder");
    scratch.write("ws/.tcl-lsp.ini", "[project]\ndialect = tcl8.6\n");
    scratch.write("ws/main.tcl", "puts hello\n");
    let (text, bundle) = scratch.report(&[]);
    assert_eq!(bundle["request"]["file"], ".");
    assert_eq!(bundle["loadTree"]["nodes"], serde_json::json!([]));
    assert_eq!(bundle["environment"]["dialect"]["tier"], "ini");
    assert_eq!(bundle["index"]["supported"], true);
    assert_eq!(bundle["index"]["enabled"], false);
    assert!(text.contains("## Saved index"));
    assert!(!text.contains("puts hello"), "no file is carried");
    scratch.assert_replays();
}

#[test]
fn the_help_says_what_a_report_carries() {
    let scratch = Scratch::new("help");
    let run = scratch.tcl(&["report", "--help"]);
    let help = String::from_utf8_lossy(&run.stdout);
    for words in [
        "load tree",
        "--replay",
        "--minimize",
        "--include-libraries",
        "credentials",
    ] {
        assert!(help.contains(words), "{words}: {help}");
    }
}
