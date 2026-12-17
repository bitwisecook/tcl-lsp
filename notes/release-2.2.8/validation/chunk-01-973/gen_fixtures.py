#!/usr/bin/env python3
"""Generate the part-2 adversarial fixtures into fx/ and fx/manifest.json.

Authoring syntax inside a template (expanded to plain Tcl):
  !NAME            ->  mark ID NAME; NAME
  !NAME | CMD      ->  mark ID NAME; CMD
  !NAME ARGS       ->  mark ID NAME; NAME ARGS
NAME may carry  @TAG (when the call is LIVE the definition navigation is
expected at the line tagged `;# D:TAG`)  and  ~  (analyser deliberately
conservative here: the PR says a retirement inside a control-flow body must not
retire the name, so a silent analyser is by design).
Declaration lines carry ` ;# D:tag`.
"""
from __future__ import annotations

import json
import re
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
FX = HERE / "fx"
HDR = "proc mark {n args} {set ::__cur $n; lappend ::__marks $n}\n"

FIXTURES: list[dict] = []
_site_re = re.compile(r"^(\s*)!(\S+?)(@\w+)?(~)?(?:\s*\|\s*(.*)|(\s.*)?)$")


def expand(text: str, start_id: int = 1):
    """Expand ! lines; returns (text, sites) with sites {id: dict}."""
    out, sites, n = [], {}, start_id
    for raw in text.split("\n"):
        m = _site_re.match(raw)
        if not m:
            out.append(raw)
            continue
        indent, name, tag, tilde, cmd, rest = m.groups()
        cmd = cmd if cmd is not None else name + (rest or "")
        out.append(f"{indent}mark {n} {name}; {cmd}")
        sites[n] = {"name": name, "live_def": tag[1:] if tag else None,
                    "by_design_silent": bool(tilde), "cmd": cmd}
        n += 1
    return "\n".join(out), sites, n


def fx(name, family, files, order=None, nav=None, note="", known=None):
    """files: str (single main.tcl-like) or {fname: template}.  Site ids run across files in order."""
    if isinstance(files, str):
        files = {"main.tcl": files}
    order = order or list(files)
    expanded, sites, nid = {}, {}, 1
    for fname in order:
        t, s, nid = expand(files[fname], nid)
        for sid, d in s.items():
            d["file"] = fname
        expanded[fname] = t
        sites.update(s)
    # site / tag line numbers
    tags = {}
    for fname, t in expanded.items():
        for i, line in enumerate(t.split("\n"), 1):
            m = re.search(r";#\s*D:(\w+)", line)
            if m:
                tags[m.group(1)] = [fname, i]
            for sid, d in sites.items():
                if d["file"] == fname and line.lstrip().startswith(f"mark {sid} "):
                    d["line1"] = i
    for d in sites.values():
        d.pop("cmd", None)
    FIXTURES.append({"name": name, "family": family, "files": expanded, "order": order,
                     "sites": {str(k): v for k, v in sites.items()}, "tags": tags,
                     "nav": nav or {}, "note": note, "known": known or []})


def sub(t, **kw):
    for k, v in kw.items():
        t = t.replace("%" + k + "%", v)
    return t


# ---------------------------------------------------------------- A. basic matrix
KINDS = {
    "proc": dict(pre="", def_="proc h {} {return 1} ;# D:%T%", call="h", H="h"),
    "alias": dict(pre="proc tgt {} {return 1}", def_="interp alias {} h {} tgt ;# D:%T%", call="h", H="h"),
    "class": dict(pre="", def_="oo::class create h {method m {} {return 1}} ;# D:%T%", call="h new", H="h"),
    "ens": dict(pre="", def_="namespace eval ens {proc f {} {return 1}; namespace export f; namespace ensemble create -command ::h} ;# D:%T%", call="h f", H="h"),
    "imp": dict(pre="namespace eval src {proc p {} {return 1}; namespace export p}",
                def_="namespace eval dst {namespace import ::src::p} ;# D:%T%", call="dst::p", H="dst::p"),
    "obj": dict(pre="oo::class create K {method m {} {return 1}}", def_="K create h ;# D:%T%", call="h m", H="h"),
}
RETIRES = {
    "proc": [("del", "rename h {}"), ("abs", "rename ::h {}"), ("ren", "rename h h_moved")],
    "alias": [("del", "rename h {}"), ("abs", "rename ::h {}"), ("ren", "rename h h_moved"), ("aliasdel", "interp alias {} h {}")],
    "class": [("del", "rename h {}"), ("abs", "rename ::h {}"), ("ren", "rename h h_moved"), ("destroy", "h destroy")],
    "ens": [("del", "rename h {}"), ("abs", "rename ::h {}"), ("ren", "rename h h_moved"), ("nsdel", "namespace delete ens")],
    "imp": [("del", "rename dst::p {}"), ("abs", "rename ::dst::p {}"), ("ren", "rename dst::p dst::q"), ("forget", "namespace eval dst {namespace forget ::src::p}")],
    "obj": [("destroy", "h destroy"), ("del", "rename h {}"), ("ren", "rename h h_moved")],
}
for kind, k in KINDS.items():
    for rname, rstmt in RETIRES[kind]:
        H, call = k["H"], k["call"]
        ren = rname == "ren"
        moved = {"imp": "dst::q"}.get(kind, "h_moved")
        mcall = call.replace(H, moved, 1)
        lines = [HDR.rstrip("\n"), k["pre"], sub(k["def_"], T="d1"),
                 f"!{H}@d1 | {call}", rstmt]
        if ren:
            lines += [f"!{moved} | {mcall}", f"!{H} | {call}"]
        else:
            lines += [f"!{H} | {call}"]
        lines += [sub(k["def_"], T="d2"), f"!{H}@d2 | {call}"]
        text = "\n".join(l for l in lines if l is not None and l != "")
        # nav: site ids: 1 live-before; then retired (and moved)
        if ren:
            nav = {"1": dict(ref_has=["D:d1", "S1"]),
                   "3": dict(ref_not=["D:d1"]), "4": dict()}
        else:
            nav = {"1": dict(ref_has=["D:d1", "S1"]), "2": dict(ref_not=["D:d1", "S1"])}
        fx(f"A_{kind}_{rname}", "A-basic", text, nav=nav,
           note=f"{kind} retired by `{rstmt}`: call before (live), after (retired), after recreation (live)")
        # A0: same, never recreated (navigation at a retired call has no later declaration to bind to)
        lines0 = [HDR.rstrip("\n"), k["pre"], sub(k["def_"], T="d1"), f"!{H}@d1 | {call}", rstmt]
        lines0 += ([f"!{moved} | {mcall}", f"!{H} | {call}"] if ren else [f"!{H} | {call}"])
        fx(f"A0_{kind}_{rname}", "A0-norecreate", "\n".join(l for l in lines0 if l),
           note=f"{kind} retired by `{rstmt}`, never recreated")

# ---------------------------------------------------------------- B. retirement contexts
CTX = {
    "if1": "if {1} {\n    %S%\n}",
    "if0": "if {0} {\n    %S%\n}",
    "ifelse": "set flag 1\nif {$flag} {\n    %S%\n} else {\n    set x 1\n}",
    "elseif": "set flag 2\nif {$flag == 1} {\n    set x 1\n} elseif {$flag == 2} {\n    %S%\n}",
    "while": "while {1} {\n    %S%\n    break\n}",
    "foreach": "foreach i {1} {\n    %S%\n}",
    "for": "for {set i 0} {$i < 1} {incr i} {\n    %S%\n}",
    "switch": "switch -- x {\n    x {\n        %S%\n    }\n}",
    "catch": "catch {\n    %S%\n}",
    "proc_called": "proc r {} {\n    %S%\n}\nr",
    "proc_never": "proc r {} {\n    %S%\n}",
    "proc_called_later": "proc r {} {\n    %S%\n}\nset unused 1\nr",
    "after": "after 0 {\n    %S%\n}\nupdate",
    "after_idle": "after idle {\n    %S%\n}\nupdate",
    "eval": "eval {\n    %S%\n}",
    "uplevel": "uplevel #0 {\n    %S%\n}",
    "nsevalabs": "namespace eval ::z {\n    %S%\n}",
    "try": "try {\n    %S%\n} on error {} {}",
    "cmdsubst": "set rc [catch {%S%}]",
    "ifcond": "if {[catch {%S%}] == 0} {\n    set x 1\n}",
    "dollar_brace": "set script {\n    %S%\n}\neval $script",
    "method_called": "oo::class create Rt {method run {} {\n    %S%\n}}\n[Rt new] run",
    "namespace_proc": "namespace eval q {proc r {} {\n    %S%\n}}\nq::r",
}
SILENT_BY_DESIGN = {"if1", "ifelse", "elseif", "while", "foreach", "for", "switch", "catch", "proc_called",
                    "proc_called_later", "after", "after_idle", "try", "ifcond", "method_called", "namespace_proc"}
for cname, wrap in CTX.items():
    combos = [("proc", "rename h {}")]
    if cname in ("if1", "if0", "while", "catch", "proc_called", "proc_never", "eval", "after"):
        combos.append(("proc", "rename h h_moved"))
    if cname in ("if1", "if0", "catch", "proc_called", "proc_never", "eval"):
        combos.append(("alias", "interp alias {} h {}"))
    for kind, rstmt in combos:
        k = KINDS[kind]
        tag = "ren" if "h_moved" in rstmt else ("aliasdel" if "interp" in rstmt else "del")
        if cname == "nsevalabs":
            stmt = rstmt.replace("rename h", "rename ::h")
        else:
            stmt = rstmt
        w = sub(wrap, S=stmt)
        tilde = "~" if cname in SILENT_BY_DESIGN else ""
        post = ["!h" + tilde + " | h"]
        if tag == "ren":
            post = ["!h_moved | h_moved", "!h" + tilde + " | h"]
        lines = [HDR.rstrip("\n"), k["pre"], sub(k["def_"], T="d1"), "!h@d1 | h", w] + post
        fx(f"B_{cname}_{kind}_{tag}", "B-context", "\n".join(l for l in lines if l),
           note=f"retire `{stmt}` inside {cname}; later calls")
# class + context subset
for cname in ("if1", "if0", "catch", "proc_called", "proc_never", "eval", "while"):
    w = sub(CTX[cname], S="rename h {}")
    tilde = "~" if cname in SILENT_BY_DESIGN else ""
    lines = [HDR.rstrip("\n"), sub(KINDS["class"]["def_"], T="d1"), "!h@d1 | h new", w, f"!h{tilde} | h new"]
    fx(f"B_{cname}_class_del", "B-context", "\n".join(lines), note=f"class deleted inside {cname}")
# retire of a name in a context, recreated at top level afterwards, plus call before recreation
for cname in ("if1", "proc_called", "catch"):
    w = sub(CTX[cname], S="rename h {}")
    tilde = "~" if cname in SILENT_BY_DESIGN else ""
    lines = [HDR.rstrip("\n"), "proc h {} {return 1} ;# D:d1", w, f"!h{tilde}", "proc h {} {return 2} ;# D:d2", "!h@d2"]
    fx(f"B_{cname}_proc_recreate", "B-context", "\n".join(lines), note=f"deleted in {cname}, recreated at top level")

# ---------------------------------------------------------------- C. call forms after retirement
CALLS = {
    "args": "h 1 2",
    "cmdsubst": "set x [h]",
    "puts_subst": "puts [h]",
    "catch_body": "catch {h} r",
    "catch_nores": "catch {h}",
    "catch_args": "catch {h 1 2} r opts",
    "eval_bare": "eval h",
    "eval_brace": "eval {h}",
    "eval_list": "eval [list h 1]",
    "eval_quoted": 'eval "h 1"',
    "uplevel0": "uplevel #0 h",
    "uplevel_brace": "uplevel #0 {h}",
    "uplevel_list": "uplevel #0 [list h]",
    "expand_list": "{*}[list h]",
    "expand_lit": "{*}h",
    "ns_eval_rel": "namespace eval a {h}",
    "ns_eval_abs": "namespace eval a {::h}",
    "ns_inscope": "namespace inscope ::a h",
    "foreach_body": "foreach i {1} {h}",
    "if_body": "if {1} {h}",
    "if_cond": "if {[catch {h}]} {set x 1}",
    "expr_sub": "expr {[h] + 1}",
    "list_cmd": "set l [list h]; {*}$l",
    "var_cmd": "set cmd h; $cmd",
    "after_call": "after 0 h; update",
    "after_brace": "after 0 {h}; update",
    "interp_eval": "interp eval {} h",
    "interp_eval_brace": "interp eval {} {h}",
    "apply": "apply {{} {h}}",
    "time": "time {h}",
    "string_cat": "set n h; $n",
    "proc_called_after": "proc w {} {h}\nw",
    "proc_defined_before_retire": "w",
    "method_body": "oo::class create Mc {method run {} {h}}\n[Mc new] run",
    "switch_arm": "switch -- 1 {1 {h}}",
    "subst_cmd": "set y [subst {[h]}]",
    "abs_head": "::h",
    "abs_head_args": "::h 1",
    "tailcall_proc": "proc tc {} {tailcall h}\ntc",
    "return_sub": "proc rs {} {return [h]}\nrs",
}
MULTI = {
    "proc_called_after": ["proc w {} {\n    !h\n}", "w"],
    "method_body": ["oo::class create Mc {method run {} {\n    !h\n}}", "[Mc new] run"],
    "tailcall_proc": ["proc tc {} {\n    !h | tailcall h\n}", "tc"],
    "return_sub": ["proc rs {} {\n    !h | return [h]\n}", "rs"],
    "proc_defined_before_retire": None,
}
for cname, call in CALLS.items():
    if cname == "proc_defined_before_retire":
        text = "\n".join([HDR.rstrip("\n"), "proc h {} {return 1} ;# D:d1", "proc w {} {\n    !h\n}", "rename h {}", "!w"])
    elif cname in MULTI:
        text = "\n".join([HDR.rstrip("\n"), "proc h {} {return 1} ;# D:d1", "rename h {}"] + MULTI[cname])
    else:
        pre = ["namespace eval a {}"] if cname == "ns_inscope" else []
        text = "\n".join([HDR.rstrip("\n"), "proc h {} {return 1} ;# D:d1"] + pre + ["!h@d1", "rename h {}", f"!h | {call}"])
    fx(f"C_{cname}", "C-callform", text, note=f"call form after deletion: {call.splitlines()[0]}")

# ---------------------------------------------------------------- D. names / namespaces
D = {}
D["ns_abs_qual_del"] = ["namespace eval a {proc h {} {return 1}} ;# D:d1", "!::a::h@d1", "rename ::a::h {}", "!::a::h"]
D["ns_rel_qual_del"] = ["namespace eval a {proc h {} {return 1}} ;# D:d1", "!a::h@d1", "rename a::h {}", "!a::h"]
D["ns_qual_head_after_abs_del"] = ["namespace eval a {proc h {} {return 1}} ;# D:d1", "rename ::a::h {}", "!a::h"]
D["ns_eval_call_after_del"] = ["namespace eval a {proc h {} {return 1}} ;# D:d1", "rename ::a::h {}", "namespace eval a {\n    !h\n}"]
D["ns_eval_call_abs_after_del"] = ["namespace eval a {proc h {} {return 1}} ;# D:d1", "rename ::a::h {}", "namespace eval a {\n    !::a::h\n}"]
D["ns_rename_inside_eval_abs"] = ["namespace eval a {proc h {} {return 1}} ;# D:d1", "namespace eval a {\n    rename ::a::h {}\n}", "namespace eval a {\n    !h\n}"]
D["ns_rename_inside_eval_rel"] = ["namespace eval a {proc h {} {return 1}} ;# D:d1", "namespace eval a {\n    rename h {}\n}", "namespace eval a {\n    !h\n}"]
D["ns_global_fallback_call"] = ["proc h {} {return 1} ;# D:d1", "namespace eval a {\n    !h@d1\n}", "rename ::h {}", "namespace eval a {\n    !h\n}"]
D["ns_shadow_then_del_global"] = ["proc h {} {return 1} ;# D:d1", "namespace eval a {proc h {} {return 2}} ;# D:d2", "namespace eval a {\n    !h@d2\n}", "rename ::h {}", "namespace eval a {\n    !h@d2\n}", "!h"]
D["ns_shadow_then_del_local"] = ["proc h {} {return 1} ;# D:d1", "namespace eval a {proc h {} {return 2}} ;# D:d2", "rename ::a::h {}", "namespace eval a {\n    !h@d1\n}", "!h@d1"]
D["ns_path"] = ["namespace eval p {proc h {} {return 1}} ;# D:d1", "namespace eval a {namespace path ::p}", "namespace eval a {\n    !h@d1\n}", "rename ::p::h {}", "namespace eval a {\n    !h\n}"]
D["ns_delete_ns"] = ["namespace eval a {proc h {} {return 1}} ;# D:d1", "!::a::h@d1", "namespace delete a", "!::a::h"]
D["ns_delete_ns_rel_call"] = ["namespace eval a {proc h {} {return 1}} ;# D:d1", "namespace delete a", "namespace eval a {\n    !h\n}"]
D["ns_delete_then_recreate"] = ["namespace eval a {proc h {} {return 1}} ;# D:d1", "namespace delete a", "namespace eval a {proc h {} {return 2}} ;# D:d2", "!::a::h@d2"]
D["ns_move_into_ns"] = ["namespace eval n {}", "proc h {} {return 1} ;# D:d1", "rename h ::n::h", "!h", "!n::h@d1", "!::n::h@d1"]
D["ns_move_out_of_ns"] = ["namespace eval n {proc h {} {return 1}} ;# D:d1", "rename ::n::h ::h", "!n::h", "!h@d1", "!::h@d1"]
D["abs_proc_rel_del"] = ["proc ::h {} {return 1} ;# D:d1", "!h@d1", "rename h {}", "!h", "!::h"]
D["rel_proc_abs_del"] = ["proc h {} {return 1} ;# D:d1", "!::h@d1", "rename ::h {}", "!::h", "!h"]
D["abs_head_only_once"] = ["proc h {} {return 1} ;# D:d1", "rename ::h {}", "!::h"]
D["abs_head_never_defined"] = ["!::never_defined"]
D["abs_after_rel_rename"] = ["proc h {} {return 1} ;# D:d1", "rename h h2", "!::h", "!::h2@d1", "!h2@d1"]
D["abs_to_abs_rename"] = ["proc ::h {} {return 1} ;# D:d1", "rename ::h ::h2", "!::h", "!::h2@d1", "!h"]
D["ns_inside_proc_call"] = ["namespace eval a {proc h {} {return 1}} ;# D:d1", "rename ::a::h {}", "proc c {} {\n    !::a::h\n}", "c"]
D["ns_qualified_proc_in_eval"] = ["namespace eval a {\n    proc h {} {return 1} ;# D:d1\n    !h@d1\n    rename h {}\n    !h\n}"]
D["ns_eval_defined_deleted_same_body"] = ["namespace eval a {\n    proc h {} {return 1} ;# D:d1\n    rename ::a::h {}\n    !h\n}"]
D["ns_eval_nested"] = ["namespace eval a {namespace eval b {proc h {} {return 1}}} ;# D:d1", "rename ::a::b::h {}", "!::a::b::h", "namespace eval a {\n    !b::h\n}"]
D["ns_import_name_then_del"] = ["namespace eval src {proc p {} {return 1}; namespace export p} ;# D:d1", "namespace import src::p", "!p@d1", "rename p {}", "!p"]
D["ns_import_then_forget"] = ["namespace eval src {proc p {} {return 1}; namespace export p} ;# D:d1", "namespace import ::src::p", "!p@d1", "namespace forget ::src::p", "!p"]
D["ns_import_orig_del"] = ["namespace eval src {proc p {} {return 1}; namespace export p} ;# D:d1", "namespace import ::src::p", "!p@d1", "rename ::src::p {}", "!p", "!::src::p"]
D["ns_import_renamed_import"] = ["namespace eval src {proc p {} {return 1}; namespace export p} ;# D:d1", "namespace import ::src::p", "rename p p2", "!p", "!p2@d1"]
D["ns_ensemble_subcmd"] = ["namespace eval e {proc f {} {return 1}; namespace export f; namespace ensemble create} ;# D:d1", "!e f", "rename ::e::f {}", "!e f"]
D["ns_current_eval_deleted_name"] = ["namespace eval a {proc h {} {return 1}} ;# D:d1", "namespace eval a {\n    rename h {}\n    !::a::h\n}"]
for name, lines in D.items():
    fx(f"D_{name}", "D-names", "\n".join([HDR.rstrip("\n")] + lines), note="name form / namespace context")

# ---------------------------------------------------------------- E. recreate patterns
RE = {
    "proc_same": "proc h {} {return 2} ;# D:d2",
    "proc_abs": "proc ::h {} {return 2} ;# D:d2",
    "proc_in_if1": "if {1} {\n    proc h {} {return 2} ;# D:d2\n}",
    "proc_in_if0": "if {0} {\n    proc h {} {return 2} ;# D:d2\n}",
    "proc_in_called_proc": "proc mk {} {\n    proc h {} {return 2} ;# D:d2\n}\nmk",
    "proc_in_uncalled_proc": "proc mk {} {\n    proc h {} {return 2} ;# D:d2\n}",
    "proc_eval": "eval {proc h {} {return 2}} ;# D:d2",
    "proc_uplevel": "uplevel #0 {proc h {} {return 2}} ;# D:d2",
    "proc_ns_eval": "namespace eval :: {proc h {} {return 2}} ;# D:d2",
    "rename_in": "proc other {} {return 2} ;# D:d2\nrename other h",
    "rename_in_abs": "proc other {} {return 2} ;# D:d2\nrename ::other ::h",
    "alias_in": "proc other {} {return 2} ;# D:d2\ninterp alias {} h {} other",
    "alias_in_if0": "proc other {} {return 2} ;# D:d2\nif {0} {interp alias {} h {} other}",
    "class_in": "oo::class create h {method m {} {return 2}} ;# D:d2",
    "import_in": "namespace eval src {proc h {} {return 2}; namespace export h} ;# D:d2\nnamespace import ::src::h",
    "import_in_if0": "namespace eval src {proc h {} {return 2}; namespace export h} ;# D:d2\nif {0} {namespace import ::src::h}",
    "defined_after_call_only": "!h\nproc h {} {return 2} ;# D:d2",
    "rename_then_old_in": "proc other {} {return 2} ;# D:d2\nrename other h\nrename h h3\nproc h {} {return 3}",
    "recreate_then_delete_again": "proc h {} {return 2} ;# D:d2\n!h@d2\nrename h {}",
    "recreate_in_catch": "catch {\n    proc h {} {return 2} ;# D:d2\n}",
    "recreate_in_while": "while {1} {\n    proc h {} {return 2} ;# D:d2\n    break\n}",
    "recreate_in_foreach": "foreach i {1} {\n    proc h {} {return 2} ;# D:d2\n}",
}
for name, rec in RE.items():
    cn = "class" in name
    call = "h new" if cn else "h"
    pre = ["oo::class create h {method m {} {return 1}} ;# D:d1"] if cn else ["proc h {} {return 1} ;# D:d1"]
    lines = [HDR.rstrip("\n")] + pre + [f"!h@d1 | {call}", "rename h {}", f"!h | {call}", rec, f"!h@d2 | {call}"]
    fx(f"E_{name}", "E-recreate", "\n".join(lines), note=f"deleted, then recreated via {name}")

# ---------------------------------------------------------------- F. rename chains
F = {
    "ab": ["proc a {} {return 1} ;# D:d1", "!a@d1", "rename a b", "!b@d1", "!a"],
    "abc": ["proc a {} {return 1} ;# D:d1", "rename a b", "rename b c", "!a", "!b", "!c@d1"],
    "abc_absolute": ["proc ::a {} {return 1} ;# D:d1", "rename ::a ::b", "rename ::b ::c", "!::a", "!::b", "!::c@d1"],
    "back": ["proc a {} {return 1} ;# D:d1", "rename a b", "rename b a", "!a@d1", "!b"],
    "swap": ["proc a {} {return 1} ;# D:d1", "proc b {} {return 2} ;# D:d2", "rename a tmp", "rename b a", "rename tmp b", "!a@d2", "!b@d1", "!tmp"],
    "swap_delete_tmp": ["proc a {} {return 1} ;# D:d1", "rename a tmp", "!a", "!tmp@d1", "rename tmp {}", "!tmp"],
    "chain_then_delete_last": ["proc a {} {return 1} ;# D:d1", "rename a b", "rename b c", "rename c {}", "!a", "!b", "!c"],
    "chain_recreate_first": ["proc a {} {return 1} ;# D:d1", "rename a b", "proc a {} {return 2} ;# D:d2", "!a@d2", "!b@d1"],
    "chain_recreate_middle": ["proc a {} {return 1} ;# D:d1", "rename a b", "rename b c", "proc b {} {return 2} ;# D:d2", "!a", "!b@d2", "!c@d1"],
    "rename_onto_existing": ["proc a {} {return 1} ;# D:d1", "proc b {} {return 2} ;# D:d2", "catch {rename a b}", "!a@d1", "!b@d2"],
    "rename_to_self": ["proc a {} {return 1} ;# D:d1", "catch {rename a a}", "!a@d1"],
    "rename_missing": ["catch {rename nosuch other}", "!other", "!nosuch"],
    "delete_missing": ["catch {rename nosuch {}}", "!nosuch"],
    "double_delete": ["proc a {} {return 1} ;# D:d1", "rename a {}", "catch {rename a {}}", "!a"],
    "alias_chain": ["proc t {} {return 1} ;# D:d1", "interp alias {} a {} t", "rename a b", "!a", "!b@d1", "rename b {}", "!b"],
    "alias_to_retired_target": ["proc t {} {return 1} ;# D:d1", "interp alias {} a {} t", "!a@d1", "rename t {}", "!a", "!t"],
    "alias_over_alias": ["proc t {} {return 1} ;# D:d1", "interp alias {} a {} t", "interp alias {} b {} a", "rename a {}", "!a", "!b"],
    "alias_chain_forwarded": ["proc t {} {return 1} ;# D:d1", "interp alias {} a {} t", "rename a b", "interp alias {} a {} t", "!a@d1", "!b@d1"],
    "builtin_moved": ["rename linsert linsert_orig", "!linsert a 0 b", "!linsert_orig a 0 b", "proc linsert {args} {return}", "!linsert x"],
    "builtin_deleted": ["rename lrange {}", "!lrange {a b} 0 0"],
    "builtin_moved_back": ["rename lsort lsort_o", "rename lsort_o lsort", "!lsort {b a}"],
    "self_rename_in_body": ["proc a {} {rename a b; return 1} ;# D:d1", "!a@d1", "!a", "!b"],
    "rename_in_proc_called": ["proc a {} {return 1} ;# D:d1", "proc mv {} {rename a b}", "mv", "!a", "!b"],
    "rename_cmdsubst": ["proc a {} {return 1} ;# D:d1", "set x [rename a b]", "!a", "!b"],
    "three_gen": ["proc a {} {return 1} ;# D:d1", "rename a b", "proc a {} {return 2} ;# D:d2", "rename a c", "proc a {} {return 3} ;# D:d3", "!a@d3", "!b@d1", "!c@d2"],
}
for name, lines in F.items():
    fx(f"F_{name}", "F-chain", "\n".join([HDR.rstrip("\n")] + lines), note="rename chain / swap / alias chain")

# ---------------------------------------------------------------- G. info commands guards
G = {
    "guard_info_commands": ["proc h {} {return 1} ;# D:d1", "rename h {}", "if {[llength [info commands h]]} {\n    !h\n}"],
    "guard_info_commands_ne": ["proc h {} {return 1} ;# D:d1", "rename h {}", "if {[info commands h] ne {}} {\n    !h\n}"],
    "guard_info_commands_live": ["proc h {} {return 1} ;# D:d1", "if {[llength [info commands h]]} {\n    !h@d1\n}"],
    "guard_info_procs": ["proc h {} {return 1} ;# D:d1", "rename h {}", "if {[info procs h] ne {}} {\n    !h\n}"],
    "guard_namespace_which": ["proc h {} {return 1} ;# D:d1", "rename h {}", "if {[namespace which h] ne {}} {\n    !h\n}"],
    "guard_ternary": ["proc h {} {return 1} ;# D:d1", "rename h {}", "set ok [expr {[llength [info commands h]] ? [h] : 0}]", "!h"],
    "recreate_if_missing": ["proc h {} {return 1} ;# D:d1", "rename h {}", "if {![llength [info commands h]]} {\n    proc h {} {return 2} ;# D:d2\n}", "!h@d2"],
    "recreate_if_missing_unconditional_call": ["proc h {} {return 1} ;# D:d1", "rename h {}", "!h", "if {![llength [info commands h]]} {\n    proc h {} {return 2} ;# D:d2\n}", "!h@d2"],
    "info_commands_after_rename": ["proc h {} {return 1} ;# D:d1", "rename h g", "if {[llength [info commands h]]} {\n    !h\n}", "if {[llength [info commands g]]} {\n    !g@d1\n}"],
    "catch_probe": ["proc h {} {return 1} ;# D:d1", "rename h {}", "if {[catch {h}]} {\n    proc h {} {return 2} ;# D:d2\n}", "!h@d2"],
    "exists_check": ["proc h {} {return 1} ;# D:d1", "rename h {}", "if {[info exists ::loaded]} {\n    !h\n}"],
    "namespace_exists": ["namespace eval a {proc h {} {return 1}} ;# D:d1", "namespace delete a", "if {[namespace exists a]} {\n    !::a::h\n}"],
    "info_commands_pattern_loop": ["proc h {} {return 1} ;# D:d1", "rename h {}", "foreach c [info commands h] {\n    !h\n}"],
}
for name, lines in G.items():
    fx(f"G_{name}", "G-guards", "\n".join([HDR.rstrip("\n")] + lines), note="info commands / guarded calls")

# ---------------------------------------------------------------- H. before-deletion / multiple calls / controls
H = {
    "call_only_before": ["proc h {} {return 1} ;# D:d1", "!h@d1", "!h@d1", "rename h {}"],
    "call_before_in_proc": ["proc h {} {return 1} ;# D:d1", "proc c {} {\n    !h\n}", "c", "rename h {}"],
    "call_before_in_proc_after_called": ["proc h {} {return 1} ;# D:d1", "proc c {} {\n    !h\n}", "rename h {}", "catch {c}"],
    "never_deleted": ["proc h {} {return 1} ;# D:d1", "!h@d1", "!h@d1"],
    "never_defined": ["!neverdef"],
    "defined_after_call": ["catch {!h}", "proc h {} {return 1} ;# D:d1", "!h@d1"],
    "proc_inside_proc_deleted": ["proc outer {} {proc inner {} {return 1}; rename inner {}}", "outer", "!inner"],
    "define_delete_define_in_proc_body": ["proc w {} {\n    proc h {} {return 1} ;# D:d1\n    rename h {}\n    !h\n}", "w"],
    "delete_before_define_same_doc": ["catch {rename h {}}", "proc h {} {return 1} ;# D:d1", "!h@d1"],
    "multi_calls_after": ["proc h {} {return 1} ;# D:d1", "rename h {}", "!h", "!h", "!h"],
    "delete_twice_recreate_between": ["proc h {} {return 1} ;# D:d1", "rename h {}", "proc h {} {return 2} ;# D:d2", "!h@d2", "rename h {}", "!h", "proc h {} {return 3} ;# D:d3", "!h@d3"],
    "comment_between": ["proc h {} {return 1} ;# D:d1", "rename h {}", "# helper is gone", "!h"],
    "semicolon_same_line": ["proc h {} {return 1} ;# D:d1", "rename h {}; !h"],
    "call_in_same_command_list": ["proc h {} {return 1} ;# D:d1", "rename h {}", "list [catch {!h}]"],
    "deleted_in_nested_ns_proc_called_before": ["proc h {} {return 1} ;# D:d1", "!h@d1", "proc d {} {rename h {}}", "d", "!h"],
    "uppercase_names": ["proc Helper {} {return 1} ;# D:d1", "rename Helper {}", "!Helper", "!helper"],
    "dollar_name": ["proc h {} {return 1} ;# D:d1", "set n h", "rename $n {}", "!h"],
    "quoted_names": ['proc "h" {} {return 1} ;# D:d1', 'rename "h" ""', "!h"],
    "braced_names": ["proc {h} {} {return 1} ;# D:d1", "rename {h} {}", "!h"],
    "name_with_colons_odd": ["proc ::h {} {return 1} ;# D:d1", "rename :::h {}", "!h"],
    "varsub_in_proc": ["proc h {} {return 1} ;# D:d1", "proc del {n} {rename $n {}}", "del h", "!h"],
    "unknown_handler_defined": ["proc unknown {args} {return handled}", "proc h {} {return 1} ;# D:d1", "rename h {}", "!h"],
    "unknown_handler_after": ["proc h {} {return 1} ;# D:d1", "rename h {}", "!h", "proc unknown {args} {return handled}", "!h"],
    "auto_path_package": ["proc h {} {return 1} ;# D:d1", "rename h {}", "package require Tcl", "!h"],
    "trace_rename": ["proc h {} {return 1} ;# D:d1", "trace add command h rename {apply {args {}}}", "rename h g", "!h", "!g@d1"],
    "trace_delete": ["proc h {} {return 1} ;# D:d1", "trace add command h delete {apply {args {}}}", "rename h {}", "!h"],
    "defined_by_namespace_ensemble_map": ["namespace eval e {proc f {} {return 1}; namespace export f; namespace ensemble create -command ::h -map {go f}}", "!h go", "rename h {}", "!h go"],
    "oo_method_deleted": ["oo::class create C {method m {} {return 1}} ;# D:d1", "C create o", "!o m", "o destroy", "!o m", "!C new"],
    "oo_class_destroy_then_new": ["oo::class create C {method m {} {return 1}} ;# D:d1", "!C new", "C destroy", "!C new"],
    "oo_class_destroy_recreate": ["oo::class create C {method m {} {return 1}} ;# D:d1", "C destroy", "oo::class create C {method m {} {return 2}} ;# D:d2", "!C@d2 new"],
    "oo_object_rename": ["oo::class create C {method m {} {return 1}} ;# D:d1", "C create o", "rename o o2", "!o m", "!o2 m"],
    "oo_create_name_reused": ["oo::class create C {method m {} {return 1}} ;# D:d1", "C create o", "o destroy", "C create o", "!o m"],
    "oo_self_delete_method": ["oo::class create C {method m {} {return 1}; method kill {} {my destroy}} ;# D:d1", "C create o", "!o m", "o kill", "!o m"],
    "oo_define_after_class_deleted_method": ["oo::class create C {method m {} {return 1}} ;# D:d1", "rename C {}", "!C new"],
    "oo_objectdefine": ["oo::object create ob", "oo::objdefine ob {method m {} {return 1}}", "!ob m", "ob destroy", "!ob m"],
    "oo_new_object_var": ["oo::class create C {method m {} {return 1}} ;# D:d1", "set o [C new]", "$o destroy", "!$o m"],
}
for name, lines in H.items():
    fx(f"H_{name}", "H-misc", "\n".join([HDR.rstrip("\n")] + lines), note="controls / misc")

# ---------------------------------------------------------------- I. multi-document workspaces
M = {}
M["m1_def_a_call_b_del_c"] = (["a.tcl", "b.tcl", "c.tcl"], {
    "a.tcl": HDR + "proc helper {} {return 1} ;# D:d1\n",
    "b.tcl": HDR + "!helper@d1\n",
    "c.tcl": HDR + "rename helper {}\n!helper\n"})
M["m2_del_c_then_call_b"] = (["a.tcl", "c.tcl", "b.tcl"], {
    "a.tcl": HDR + "proc helper {} {return 1} ;# D:d1\n",
    "c.tcl": HDR + "rename helper {}\n",
    "b.tcl": HDR + "!helper\n"})
M["m3_def_del_same_doc_call_other"] = (["a.tcl", "b.tcl"], {
    "a.tcl": HDR + "proc helper {} {return 1} ;# D:d1\nrename helper {}\n",
    "b.tcl": HDR + "!helper\n"})
M["m4_def_rename_same_doc_call_other_old"] = (["a.tcl", "b.tcl"], {
    "a.tcl": HDR + "proc helper {} {return 1} ;# D:d1\nrename helper saved\n",
    "b.tcl": HDR + "!helper\n!saved@d1\n"})
M["m5_def_in_a_recreate_in_b"] = (["a.tcl", "b.tcl"], {
    "a.tcl": HDR + "proc helper {} {return 1} ;# D:d1\n",
    "b.tcl": HDR + "rename helper {}\n!helper\nproc helper {} {return 2} ;# D:d2\n!helper@d2\n"})
M["m6_call_in_a_def_in_b"] = (["b.tcl", "a.tcl"], {
    "b.tcl": HDR + "proc helper {} {return 1} ;# D:d1\n",
    "a.tcl": HDR + "!helper@d1\n"})
M["m7_alias_a_del_a_call_b"] = (["a.tcl", "b.tcl"], {
    "a.tcl": HDR + "proc tgt {} {return 1} ;# D:d1\ninterp alias {} h {} tgt\ninterp alias {} h {}\n",
    "b.tcl": HDR + "!h\n"})
M["m8_class_del_a_call_b"] = (["a.tcl", "b.tcl"], {
    "a.tcl": HDR + "oo::class create C {method m {} {return 1}} ;# D:d1\nrename C {}\n",
    "b.tcl": HDR + "!C new\n"})
M["m9_two_docs_same_name"] = (["a.tcl", "b.tcl"], {
    "a.tcl": HDR + "proc helper {} {return 1} ;# D:d1\n!helper@d1\nrename helper {}\n!helper\n",
    "b.tcl": HDR + "proc helper {} {return 2} ;# D:d2\n!helper@d2\n"})
M["m10_def_a_call_a_b_del_b_call_a_after"] = (["a.tcl", "b.tcl", "a2.tcl"], {
    "a.tcl": HDR + "proc helper {} {return 1} ;# D:d1\n!helper@d1\n",
    "b.tcl": HDR + "rename helper {}\n",
    "a2.tcl": HDR + "!helper\n"})
M["m11_chain_across_docs"] = (["a.tcl", "b.tcl", "c.tcl"], {
    "a.tcl": HDR + "proc helper {} {return 1} ;# D:d1\nrename helper saved\n",
    "b.tcl": HDR + "rename saved current\n",
    "c.tcl": HDR + "!helper\n!saved\n!current@d1\n"})
M["m12_proc_a_del_in_a_ns_call_b"] = (["a.tcl", "b.tcl"], {
    "a.tcl": HDR + "namespace eval n {proc helper {} {return 1}} ;# D:d1\nrename ::n::helper {}\n",
    "b.tcl": HDR + "!::n::helper\nnamespace eval n {\n    !helper\n}\n"})
M["m13_def_a_del_then_recreate_a_call_b"] = (["a.tcl", "b.tcl"], {
    "a.tcl": HDR + "proc helper {} {return 1} ;# D:d1\nrename helper {}\nproc helper {} {return 2} ;# D:d2\n",
    "b.tcl": HDR + "!helper@d2\n"})
M["m14_ns_del_a_call_b"] = (["a.tcl", "b.tcl"], {
    "a.tcl": HDR + "namespace eval n {proc helper {} {return 1}} ;# D:d1\nnamespace delete n\n",
    "b.tcl": HDR + "!::n::helper\n"})
M["m15_subdir_docs"] = (["lib/a.tcl", "app/b.tcl"], {
    "lib/a.tcl": HDR + "proc helper {} {return 1} ;# D:d1\nrename helper {}\n",
    "app/b.tcl": HDR + "!helper\n"})
for name, (order, files) in M.items():
    fx(f"I_{name}", "I-multidoc", files, order=order, note="multi-document workspace")

# ---------------------------------------------------------------- write
def main():
    if FX.exists():
        for p in FX.iterdir():
            if p.name == "part1":
                continue
            shutil.rmtree(p) if p.is_dir() else p.unlink()
    FX.mkdir(exist_ok=True)
    names = [f["name"] for f in FIXTURES]
    assert len(names) == len(set(names)), "duplicate fixture names"
    for f in FIXTURES:
        d = FX / f["name"]
        for fname, text in f["files"].items():
            p = d / fname
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text(text if text.endswith("\n") else text + "\n")
    (FX / "manifest.json").write_text(json.dumps(FIXTURES, indent=1))
    from collections import Counter
    print(len(FIXTURES), "fixtures", sum(len(f["sites"]) for f in FIXTURES), "sites", dict(Counter(f["family"] for f in FIXTURES)))


main()
