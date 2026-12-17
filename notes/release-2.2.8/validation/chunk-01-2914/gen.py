"""Fixture generator for chunk-01 (#2914) validation. Imported by run.py."""

# --- what makes the module opaque -------------------------------------------
OPAQUE = {
    "pkgknown": "package require tcltest\n",
    "pkghttp": "package require http\n",
    "pkgunknown": "catch {package require NoSuchPkgXyz}\n",
    "importglob": "namespace eval ::src {proc decoy {} {}; namespace export decoy}\nnamespace import ::src::*\n",
    "importexact": "namespace eval ::src {proc decoy {} {}; namespace export decoy}\nnamespace import ::src::decoy\n",
    "tcltestimport": "package require tcltest\nnamespace import ::tcltest::*\n",
    "sourcecomputed": "set d [file dirname [info script]]\ncatch {source [file join $d none_such.tcl]}\n",
    "evalcomputed": "set s {set zz 1}\neval $s\n",
    "uplevelcomputed": "set s {set zz 1}\nuplevel #0 $s\n",
}

# --- how the later definer is created. (definition, call-expression) ---------
BODY = "{args} {return obj}"
DEFINER = {
    "proc": (f"proc Make {BODY}\n", "Make new"),
    "nseval": (f"namespace eval n {{proc Make {BODY}}}\n", "n::Make new"),
    "qualified": (f"namespace eval ns {{}}\nproc ::ns::Make {BODY}\n", "::ns::Make new"),
    "procif": (f"if {{1}} {{proc Make {BODY}}}\n", "Make new"),
    "procifinfo": (f"if {{[info commands Make] eq \"\"}} {{proc Make {BODY}}}\n", "Make new"),
    "alias": (f"proc Impl {BODY}\ninterp alias {{}} Make {{}} Impl\n", "Make new"),
    "tcloo": ("oo::class create Make {method m {} {return obj}}\n", "Make new"),
    "applylit": (f"apply {{{{}} {{proc Make {BODY}}}}}\n", "Make new"),
    "applyname": (f"apply {{{{n}} {{proc $n {BODY}}}}} Make\n", "Make new"),
}

FIX = {}   # name -> dict(src=, intent=, group=, note=)


def add(name, src, intent, group, note=""):
    assert name not in FIX, name
    FIX[name] = dict(src=src, intent=intent, group=group, note=note)


# ---- positives: O x D, read inside a procedure -------------------------------
for o, osrc in OPAQUE.items():
    for d, (dsrc, call) in DEFINER.items():
        src = osrc + dsrc + f"proc run {{}} {{\n    set q [{call}]\n    puts $absent\n}}\nrun\n"
        # intended: applyname computes the proc name -> unseen -> conservative
        intent = "W210" if d != "applyname" else "silent-conservative"
        add(f"pos_{o}_{d}_inproc", src, intent, "positive-inproc")

# ---- positives: top-level read (the original shape) --------------------------
for o, osrc in OPAQUE.items():
    for d in ("proc", "nseval", "alias"):
        dsrc, call = DEFINER[d]
        add(f"pos_{o}_{d}_top", osrc + dsrc + f"set q [{call}]\nputs $absent\n", "W210", "positive-top")

# ---- positives: more shapes ---------------------------------------------------
P = "package require tcltest\n"
add("pos_proc_inside_nsproc_read", P + "namespace eval n {\n    proc Make {args} {return obj}\n    proc run {} {Make new; puts $absent}\n    run\n}\n", "W210", "positive-shape")
add("pos_redefine_twice", P + "proc Make {args} {return a}\nproc Make {args} {return b}\nproc run {} {Make new; puts $absent}\nrun\n", "W210", "positive-shape")
add("pos_two_procs", P + "proc A {} {return 1}\nproc B {} {return 2}\nproc run {} {A; B; puts $absent}\nrun\n", "W210", "positive-shape")
add("pos_proc_in_proc", P + "proc outer {} {\n    proc Make {args} {return obj}\n    Make new\n    puts $absent\n}\nouter\n", "W210", "positive-shape")
add("pos_proc_in_catch", P + "catch {proc Make {args} {return obj}}\nproc run {} {Make new; puts $absent}\nrun\n", "W210", "positive-shape")
add("pos_proc_in_foreach", P + "foreach i {1} {proc Make {args} {return obj}}\nproc run {} {Make new; puts $absent}\nrun\n", "W210", "positive-shape")
add("pos_unseen_after_read", P + "proc Make {args} {return obj}\nproc run {} {Make new; puts $absent}\nrun\nset cmd Make\n$cmd new\n", "W210", "positive-shape")
add("pos_proc_args_default", P + "proc Make {{a 1} args} {return $a}\nproc run {} {Make; puts $absent}\nrun\n", "W210", "positive-shape")
add("pos_global_var_topread", P + "proc Make {args} {return obj}\nMake new\nif {[info exists x]} {puts hi}\nputs $absent\n", "W210", "positive-shape")
add("pos_two_opaque", "package require tcltest\nnamespace eval ::src {proc decoy {} {}; namespace export decoy}\nnamespace import ::src::*\nproc Make {args} {return obj}\nproc run {} {Make new; puts $absent}\nrun\n", "W210", "positive-shape")
add("pos_opaque_in_proc_body_call", P + "proc Make {args} {return obj}\nproc Helper {} {Make new}\nproc run {} {Helper; puts $absent}\nrun\n", "W210", "positive-shape")
add("pos_alias_after_import_glob_literal_target", OPAQUE["importglob"] + "proc Impl {args} {return obj}\ninterp alias {} Make {} ::Impl\nproc run {} {Make new; puts $absent}\nrun\n", "W210", "positive-shape")
add("pos_oo_method_call", P + "oo::class create C {method m {} {return obj}}\nproc run {} {set o [C new]; $o m; puts $absent}\nrun\n", "W210", "positive-shape", "TclOO; 8.6+ only natively")
add("pos_oo_with_ns_import", OPAQUE["tcltestimport"] + "oo::class create C {method m {} {return obj}}\nproc run {} {set o [C new]; $o m; puts $absent}\nrun\n", "W210", "positive-shape")

# ---- negatives: genuinely unseen call that sets the variable (native rc 0) ----
SETTER = "uplevel 1 {set absent 1}"
for o in ("pkgknown", "importglob", "none"):
    osrc = OPAQUE.get(o, "")
    add(f"neg_{o}_computedname", osrc + f"proc Make {{args}} {{{SETTER}}}\nproc run {{}} {{set cmd Make; $cmd new; puts $absent}}\nrun\n", "silent-ok", "negative-unseen")
    add(f"neg_{o}_setcmd", osrc + f"proc Make {{args}} {{{SETTER}}}\nset cmd Make\nproc run {{}} {{global cmd; [set cmd] new; puts $absent}}\nrun\n", "silent-ok", "negative-unseen")
    add(f"neg_{o}_evaldef", osrc + f"set def {{proc Make {{args}} {{{SETTER}}}}}\neval $def\nproc run {{}} {{Make new; puts $absent}}\nrun\n", "silent-ok", "negative-unseen")
    add(f"neg_{o}_evaldef_top", osrc + f"set def {{proc Make {{args}} {{uplevel #0 {{set absent 1}}}}}}\neval $def\nMake new\nputs $absent\n", "silent-ok", "negative-unseen")
    add(f"neg_{o}_renamedproc", osrc + f"rename proc ::saved\ninterp alias {{}} [string trim {{ proc }}] {{}} ::saved\nproc Make {{args}} {{{SETTER}}}\nproc run {{}} {{Make new; puts $absent}}\nrun\n", "silent-ok", "negative-unseen")
    add(f"neg_{o}_aliascomputed", osrc + f"proc Impl {{args}} {{{SETTER}}}\nset t Impl\ninterp alias {{}} Make {{}} $t\nproc run {{}} {{Make new; puts $absent}}\nrun\n", "silent-ok", "negative-unseen")
    add(f"neg_{o}_applyname", osrc + f"apply {{{{n}} {{proc $n {{args}} {{{SETTER}}}}}}} Make\nproc run {{}} {{Make new; puts $absent}}\nrun\n", "silent-ok", "negative-unseen")
    add(f"neg_{o}_ooset", osrc + f"oo::class create Make {{method m {{}} {{uplevel 1 {{set absent 1}}}}}}\nproc run {{}} {{set o [Make new]; $o m; puts $absent}}\nrun\n", "silent-ok", "negative-unseen", "TclOO method sets caller var")

# ---- literal procs that really set the variable (upvar etc.): any W210 is FP ---
SETTERS = {
    "upvar1": ("proc Make {args} {upvar 1 absent a; set a 1}", "proc run {} {Make new; puts $absent}\nrun\n"),
    "uplevel1": ("proc Make {args} {uplevel 1 {set absent 1}}", "proc run {} {Make new; puts $absent}\nrun\n"),
    "uplevel1list": ("proc Make {args} {uplevel 1 [list set absent 1]}", "proc run {} {Make new; puts $absent}\nrun\n"),
    "upvarname": ("proc Make {n} {upvar 1 $n v; set v 1}", "proc run {} {Make absent; puts $absent}\nrun\n"),
    "global_top": ("proc Make {args} {global absent; set absent 1}", "Make new\nputs $absent\n"),
    "nsset_top": ("proc Make {args} {set ::absent 1}", "Make new\nputs $absent\n"),
    "uplevel0_top": ("proc Make {args} {uplevel #0 {set absent 1}}", "Make new\nputs $absent\n"),
    "upvar0_top": ("proc Make {args} {upvar #0 absent a; set a 1}", "Make new\nputs $absent\n"),
    "upvar_top": ("proc Make {args} {upvar 1 absent a; set a 1}", "Make new\nputs $absent\n"),
    "uplevel1_top": ("proc Make {args} {uplevel 1 {set absent 1}}", "Make new\nputs $absent\n"),
    "variable_ns": ("namespace eval n {variable absent; proc Make {} {variable absent; set absent 1}}", "n::Make\nnamespace eval n {puts $absent}\n"),
    "arrayset_top": ("proc Make {args} {global absent; array set absent {a 1}}", "Make new\nputs $absent(a)\n"),
    "dictlap_top": ("proc Make {args} {global absent; dict set absent a 1}", "Make new\nputs [dict get $absent a]\n"),
    "nestedhelper": ("proc Set {} {uplevel 2 {set absent 1}}\nproc Make {args} {Set}", "proc run {} {Make new; puts $absent}\nrun\n"),
}
for o in ("pkgknown", "importglob", "none"):
    osrc = OPAQUE.get(o, "")
    for k, (m, rd) in SETTERS.items():
        add(f"set_{o}_{k}", osrc + m + "\n" + rd, "silent-ok", "negative-setter")


# ---- negatives at top level (global read; unseen call may set the global) ----
GSET = "uplevel #0 {set absent 1}"
for o in ("pkgknown", "importglob", "none"):
    osrc = OPAQUE.get(o, "")
    add(f"negtop_{o}_computedname", osrc + f"proc Make {{args}} {{{GSET}}}\nset cmd Make\n$cmd new\nputs $absent\n", "silent-ok", "negative-top")
    add(f"negtop_{o}_setcmd", osrc + f"proc Make {{args}} {{{GSET}}}\nset cmd Make\n[set cmd] new\nputs $absent\n", "silent-ok", "negative-top")
    add(f"negtop_{o}_renamedproc", osrc + f"rename proc ::saved\ninterp alias {{}} [string trim {{ proc }}] {{}} ::saved\nproc Make {{args}} {{{GSET}}}\nMake new\nputs $absent\n", "silent-ok", "negative-top")
    add(f"negtop_{o}_aliascomputed", osrc + f"proc Impl {{args}} {{{GSET}}}\nset t Impl\ninterp alias {{}} Make {{}} $t\nMake new\nputs $absent\n", "silent-ok", "negative-top")
    add(f"negtop_{o}_applyname", osrc + f"apply {{{{n}} {{proc $n {{args}} {{{GSET}}}}}}} Make\nMake new\nputs $absent\n", "silent-ok", "negative-top")
    add(f"negtop_{o}_ooset", osrc + f"oo::class create Make {{method m {{}} {{uplevel #0 {{set absent 1}}}}}}\nset o [Make new]\n$o m\nputs $absent\n", "silent-ok", "negative-top")

# ---- extra shapes / redefinition investigation --------------------------------
add("pos_opaque_after_proc_inproc", "proc Make {args} {return obj}\npackage require tcltest\nproc run {} {Make new; puts $absent}\nrun\n", "W210", "positive-shape")
add("pos_pkg_inside_proc", "proc Make {args} {return obj}\nproc run {} {package require tcltest; Make new; puts $absent}\nrun\n", "W210", "positive-shape")
add("pos_redefine_twice_nopkg", "proc Make {args} {return a}\nproc Make {args} {return b}\nproc run {} {Make new; puts $absent}\nrun\n", "W210", "positive-redefine")
add("pos_redefine_twice_top_pkg", P + "proc Make {args} {return a}\nproc Make {args} {return b}\nMake new\nputs $absent\n", "W210", "positive-redefine")
add("pos_redefine_twice_top_nopkg", "proc Make {args} {return a}\nproc Make {args} {return b}\nMake new\nputs $absent\n", "W210", "positive-redefine")
add("pos_redefine_pkg_between", "proc Make {args} {return a}\n" + P + "proc Make {args} {return b}\nproc run {} {Make new; puts $absent}\nrun\n", "W210", "positive-redefine")
add("pos_two_differently_named_inproc", P + "proc A {args} {return a}\nproc B {args} {return b}\nproc run {} {A; B; puts $absent}\nrun\n", "W210", "positive-redefine")
add("pos_redefine_diff_bodies_ns", P + "namespace eval n {proc Make {args} {return a}; proc Make {args} {return b}}\nproc run {} {n::Make; puts $absent}\nrun\n", "W210", "positive-redefine")
add("pos_redefine_after_rename", P + "proc Make {args} {return a}\nrename Make Old\nproc Make {args} {return b}\nproc run {} {Make; puts $absent}\nrun\n", "W210", "positive-redefine")


# ---- adversarial: fix must not create false W210 / must keep real ones --------
ADV = {
    # (source after opacity, intent)
    "deep_computed_cmd_in_body": ("set ::c uplevel\nproc Make {args} {$::c #0 {set absent 1}}\nMake new\nputs $absent\n", "silent-ok"),
    "deep_eval_in_body": ("set ::code {set ::absent 1}\nproc Make {args} {eval $::code}\nMake new\nputs $absent\n", "silent-ok"),
    "alias_to_set": ("interp alias {} Mk {} set absent 1\nMk\nputs $absent\n", "silent-ok"),
    "alias_to_proc_setter": ("proc Impl {args} {global absent; set absent 1}\ninterp alias {} Make {} ::Impl\nMake new\nputs $absent\n", "silent-ok"),
    "ns_variable_proc_setter": ("namespace eval n {variable absent; proc Make {} {variable absent; set absent 1}}\nn::Make\nputs $n::absent\n", "silent-ok"),
    "nsupvar_setter": ("namespace eval n {proc Make {} {namespace upvar :: absent a; set a 1}}\nn::Make\nputs $absent\n", "silent-ok"),
    "proc_in_cond_info": ("if {[info exists env(HOME)]} {proc Make {args} {return obj}}\nMake new\nputs $absent\n", "W210"),
    "proc_then_unseen_after_read": ("proc Make {args} {return obj}\nMake new\nputs $absent\nset c Make\n$c new\n", "W210"),
    "ns_proc_call_from_ns": ("namespace eval n {proc Make {args} {return obj}; Make new; puts $absent}\n", "W210"),
    "proc_in_ns_called_via_global_fallback": ("proc Make {args} {return obj}\nnamespace eval n {Make new; puts $absent}\n", "W210"),
    "proc_with_catch_call": ("proc Make {args} {return obj}\ncatch {Make new}\nputs $absent\n", "W210"),
    "proc_call_in_if": ("proc Make {args} {return obj}\nif {1} {Make new}\nputs $absent\n", "W210"),
    "proc_call_in_foreach": ("proc Make {args} {return obj}\nforeach i {1 2} {Make new}\nputs $absent\n", "W210"),
    "proc_call_in_while_setter": ("proc Make {args} {global absent; set absent 1}\nset i 0\nwhile {$i < 1} {Make new; incr i}\nputs $absent\n", "silent-ok"),
}
for o in ("pkgknown", "importglob", "tcltestimport"):
    for k, (body, intent) in ADV.items():
        add(f"adv_{o}_{k}", OPAQUE[o] + body, intent, "adversarial")

# make every fixture ending in newline
for v in FIX.values():
    if not v["src"].endswith("\n"):
        v["src"] += "\n"
