#!/usr/bin/env python3
"""Generate the #3060 adversarial fixtures. Usage: gen_fixtures.py OUTDIR"""
import sys, os, json
out = sys.argv[1]
os.makedirs(out, exist_ok=True)
F = {}   # name -> (source, category)

CLS = {"core": "tcl::chan::core", "events": "tcl::chan::events", "xform": "tcl::transform::core"}
def req(c):
    return "package require %s\n" % CLS[c]

def add(name, src, cat):
    assert name not in F, name
    F[name] = (src, cat)

# ---- A. create / new forms, per class
for k, c in CLS.items():
    q = "::" + c
    add(f"a-{k}-create1", req(k) + f"set o [{q} create ::O1]\nputs $o\n", "create-new")
    add(f"a-{k}-create1-unq", req(k) + f"set o [{c} create ::O1]\nputs $o\n", "create-new")
    add(f"a-{k}-create0", req(k) + f"catch {{{q} create}} e\nputs $e\n", "create-new-err")
    add(f"a-{k}-create0-bare", req(k) + f"{q} create\n", "create-new-err")
    add(f"a-{k}-create2", req(k) + f"set o [{q} create ::O1 extra]\n", "create-new-extra")
    add(f"a-{k}-create3", req(k) + f"set o [{q} create ::O1 a b]\n", "create-new-extra")
    add(f"a-{k}-new0", req(k) + f"set o [{q} new]\nputs [info object class $o]\n", "create-new")
    add(f"a-{k}-new1", req(k) + f"set o [{q} new extra]\n", "create-new-extra")
    add(f"a-{k}-new2", req(k) + f"set o [{q} new a b]\n", "create-new-extra")
    add(f"a-{k}-create-var", req(k) + f"set n ::O9\nset o [{q} create $n]\n", "create-new")
    add(f"a-{k}-create-proc", req(k) + f"proc mk {{}} {{\n    return [{q} create ::OP]\n}}\nmk\n", "create-new")
    add(f"a-{k}-create-ns", req(k) + f"namespace eval foo {{\n    set o [{q} create ::O1]\n}}\n", "create-new")
    add(f"a-{k}-create-relname", req(k) + f"set o [{q} create O1]\nputs $o\n", "create-new")
    add(f"a-{k}-create-brace", req(k) + f"set o [{q} create {{::O 1}}]\nputs $o\n", "create-new")
    add(f"a-{k}-create-catch", req(k) + f"if {{[catch {{{q} create ::O1}} e]}} {{puts $e}}\n", "create-new")
    add(f"a-{k}-create-twice", req(k) + f"{q} create ::O1\n{q} create ::O1\n", "create-new-dup")
    add(f"a-{k}-create-ns-rel", req(k) + f"namespace eval foo {{\n    tcl::chan::{c.split('::')[-1]} create ::O1\n}}\n", "create-new-ns")
    add(f"a-{k}-create-after-destroy", req(k) + f"set o [{q} create ::O1]\n$o destroy\n$o destroy\n", "create-new-dup")
    add(f"a-{k}-create-nopkg", f"set o [{q} create ::O1]\n", "no-require")
    add(f"a-{k}-new-nopkg", f"set o [{q} new]\n", "no-require")

# ---- B. instance methods
meths_core = [("initialize ch read", "ok-ish"), ("initialize ch", "err"), ("initialize", "err"), ("initialize a b c", "err"),
              ("finalize ch", "ok"), ("finalize", "err"), ("finalize a b", "err"), ("destroy", "ok"), ("destroy x", "err"),
              ("nosuch", "err"), ("read ch 10", "err"), ("write ch x", "err"), ("blocked ch", "err"), ("watch ch read", "err-core"),
              ("Allowance a b", "err"), ("Update", "err")]
for i, (m, _) in enumerate(meths_core):
    add(f"b-core-m{i:02d}", req("core") + f"set o [::tcl::chan::core new]\n$o {m}\n", "inst-core")
    add(f"b-xform-m{i:02d}", req("xform") + f"set o [::tcl::transform::core new]\n$o {m}\n", "inst-xform")
meths_ev = ["initialize ch read", "finalize ch", "finalize", "watch ch {read write}", "watch ch", "watch", "watch a b c",
            "allow", "allow read", "allow read write", "disallow", "disallow read", "disallow read write", "destroy",
            "Allowance read 1", "Update", "Post", "nosuch", "read ch 1", "blocked ch", "allowance", "my destroy"]
for i, m in enumerate(meths_ev):
    add(f"b-events-m{i:02d}", req("events") + f"set o [::tcl::chan::events new]\n$o {m}\n", "inst-events")
add("b-events-allow-then-watch", req("events") + "set o [::tcl::chan::events new]\n$o allow read\n$o watch ch {read}\n$o disallow read\n$o finalize ch\n", "inst-events")
add("b-events-dollar-method", req("events") + "set o [::tcl::chan::events new]\nset m watch\n$o $m ch read\n", "inst-events")
add("b-events-inline", req("events") + "[::tcl::chan::events new] allow read\n", "inst-events")
add("b-events-inline-bad", req("events") + "[::tcl::chan::events new] frobnicate\n", "inst-events")
add("b-events-info-methods", req("events") + "set o [::tcl::chan::events new]\nputs [lsort [info object methods $o -all]]\n", "inst-events")
add("b-core-info-methods", req("core") + "set o [::tcl::chan::core new]\nputs [lsort [info object methods $o -all]]\n", "inst-core")

# ---- C. chan create
handler = """oo::class create H {
    superclass ::tcl::chan::events
    method read {ch n} { return abc }
    method write {ch d} { return [string length $d] }
}
"""
add("c-chan-create-sub", req("events") + handler + "set h [H new]\nset ch [chan create {read write} $h]\nputs [read $ch 3]\nclose $ch\n", "chan-create")
add("c-chan-create-sub-ro", req("events") + handler + "set h [H new]\nset ch [chan create {read} $h]\nputs [read $ch 3]\nclose $ch\n", "chan-create")
add("c-chan-create-core-direct", req("core") + "set h [::tcl::chan::core new]\nset ch [chan create {read} $h]\nclose $ch\n", "chan-create")
add("c-chan-create-events-direct", req("events") + "set h [::tcl::chan::events new]\nset ch [chan create {read write} $h]\nclose $ch\n", "chan-create")
add("c-chan-create-oneline", req("events") + "set ch [chan create {read write} [::tcl::chan::events new]]\n", "chan-create")
add("c-chan-create-badmode", req("events") + handler + "chan create {bogus} [H new]\n", "chan-create")
add("c-chan-create-noobj", req("events") + "chan create {read}\n", "chan-create")
add("c-chan-create-named", req("events") + handler + "H create ::hh\nset ch [chan create {read write} ::hh]\nclose $ch\n", "chan-create")
add("c-transform-chan", req("xform") + """oo::class create T {
    superclass ::tcl::transform::core
    method read {ch d} { return $d }
    method write {ch d} { return $d }
    method finalize {ch} { next $ch }
}
set f [file tempfile p]
close $f
set ch [open $p w]
chan push $ch [T new]
puts $ch hi
close $ch
file delete $p
""", "chan-create")

# ---- D. introspection
for k, c in CLS.items():
    q = "::" + c
    add(f"d-{k}-info-object-class", req(k) + f"set o [{q} new]\nputs [info object class $o]\n", "introspect")
    add(f"d-{k}-info-superclasses", req(k) + f"puts [info class superclasses {q}]\n", "introspect")
    add(f"d-{k}-info-instances", req(k) + f"{q} create ::OI\nputs [info class instances {q}]\n", "introspect")
    add(f"d-{k}-info-isa", req(k) + f"set o [{q} new]\nputs [info object isa object $o]\nputs [info object isa class {q}]\nputs [info object isa typeof $o {q}]\n", "introspect")
    add(f"d-{k}-info-methods-class", req(k) + f"puts [lsort [info class methods {q} -all]]\n", "introspect")
    add(f"d-{k}-info-subclasses", req(k) + f"puts [info class subclasses {q}]\n", "introspect")
    add(f"d-{k}-info-constructor", req(k) + f"catch {{info class constructor {q}}} e\nputs $e\n", "introspect")
    add(f"d-{k}-info-commands", req(k) + f"puts [llength [info commands {q}]]\n", "introspect")

# ---- E. oo::define / mixin / subclass
for k, c in CLS.items():
    q = "::" + c
    add(f"e-{k}-define-method", req(k) + f"oo::define {q} method extra {{}} {{return 1}}\nset o [{q} new]\nputs [$o extra]\n", "oo-define")
    add(f"e-{k}-define-then-bad", req(k) + f"oo::define {q} method extra {{}} {{return 1}}\nset o [{q} new]\n$o extra 1 2\n", "oo-define")
    add(f"e-{k}-subclass-super", req(k) + f"oo::class create H {{\n    superclass {q}\n}}\nH create ::h\n", "subclass")
    add(f"e-{k}-subclass-super-unq", req(k) + f"oo::class create H {{\n    superclass {c}\n}}\nH create ::h\n", "subclass")
    add(f"e-{k}-subclass-new", req(k) + f"oo::class create H {{\n    superclass {q}\n}}\nset h [H new]\nputs [info object class $h]\n", "subclass")
    add(f"e-{k}-subclass-create-noname", req(k) + f"oo::class create H {{\n    superclass {q}\n}}\nH create\n", "subclass-err")
    add(f"e-{k}-subclass-method", req(k) + f"oo::class create H {{\n    superclass {q}\n    method hello {{}} {{ return hi }}\n}}\nset h [H new]\nputs [$h hello]\n", "subclass")
    add(f"e-{k}-subclass-method-bad", req(k) + f"oo::class create H {{\n    superclass {q}\n    method hello {{}} {{ return hi }}\n}}\nset h [H new]\n$h hello extra\n", "subclass")
    add(f"e-{k}-subclass-next", req(k) + f"oo::class create H {{\n    superclass {q}\n    method finalize {{c}} {{ next $c }}\n}}\nset h [H new]\n$h finalize ch\n", "subclass")
    add(f"e-{k}-subclass-ctor", req(k) + f"oo::class create H {{\n    superclass {q}\n    constructor {{a}} {{ set x $a }}\n}}\nH create ::h 1\n", "subclass")
    add(f"e-{k}-subclass-ctor-bad", req(k) + f"oo::class create H {{\n    superclass {q}\n    constructor {{a}} {{ set x $a }}\n}}\nH create ::h\n", "subclass")
    add(f"e-{k}-subclass-ctor-extra", req(k) + f"oo::class create H {{\n    superclass {q}\n    constructor {{a}} {{ set x $a }}\n}}\nH create ::h 1 2\n", "subclass")
    add(f"e-{k}-subclass-nosuper", f"{'package require ' + c}\noo::class create H {{\n    method m {{}} {{}}\n}}\nH create ::h\n", "subclass")
    add(f"e-{k}-subclass-nopkg", f"oo::class create H {{\n    superclass {q}\n}}\nH create ::h\n", "subclass-err")
    add(f"e-{k}-mixin", req(k) + f"oo::class create M {{\n    method mm {{}} {{return 1}}\n}}\noo::define {q} mixin M\nset o [{q} new]\nputs [$o mm]\n", "mixin")
    add(f"e-{k}-obj-mixin", req(k) + f"oo::class create M {{\n    method mm {{}} {{return 1}}\n}}\nset o [{q} new]\noo::objdefine $o mixin M\nputs [$o mm]\n", "mixin")
    add(f"e-{k}-class-as-mixin", req(k) + f"oo::class create H {{\n    mixin {q}\n}}\nset h [H new]\n", "mixin")
    add(f"e-{k}-oo-class-create-super-after", req(k) + f"oo::class create H\noo::define H superclass {q}\nH create ::h\n", "subclass")
    add(f"e-{k}-define-self-method", req(k) + f"oo::define {q} {{ method zap {{}} {{}} }}\n{q} create ::z\n::z zap\n", "oo-define")
    add(f"e-{k}-singleton-objdefine", req(k) + f"set o [{q} new]\noo::objdefine $o method only {{}} {{return 1}}\nputs [$o only]\n", "oo-define")

# ---- F. class as plain command
for k, c in CLS.items():
    q = "::" + c
    add(f"f-{k}-bare-name", req(k) + f"{q} ::OBARE\n", "plain-cmd-err")
    add(f"f-{k}-bare-noargs", req(k) + f"{q}\n", "plain-cmd-err")
    add(f"f-{k}-wrong-sub", req(k) + f"{q} frobnicate\n", "plain-cmd-err")
    add(f"f-{k}-wrong-sub-args", req(k) + f"{q} frobnicate a b\n", "plain-cmd-err")
    add(f"f-{k}-wrong-sub-caught", req(k) + f"catch {{{q} frobnicate}} e\nputs $e\n", "plain-cmd-err")
    add(f"f-{k}-destroy", req(k) + f"{q} destroy\n", "plain-cmd")
    add(f"f-{k}-destroy-extra", req(k) + f"{q} destroy x\n", "plain-cmd-err")
    add(f"f-{k}-create-prefix", req(k) + f"{q} crea ::O1\n", "plain-cmd-err")
    add(f"f-{k}-new-prefix", req(k) + f"{q} ne\n", "plain-cmd-err")
    add(f"f-{k}-upper-create", req(k) + f"{q} Create ::O1\n", "plain-cmd-err")
    add(f"f-{k}-method-on-class", req(k) + f"{q} initialize a b\n", "plain-cmd-err")
    add(f"f-{k}-unknown-ok", req(k) + f"{q} unknown\n", "plain-cmd-err")
    add(f"f-{k}-self-create", req(k) + f"{q} create ::O1\n::O1 create ::O2\n", "plain-cmd-err")
    add(f"f-{k}-class-vs-obj", req(k) + f"set o [{q} new]\n$o new\n", "plain-cmd-err")
    add(f"f-{k}-class-info-cmd", req(k) + f"puts [info commands {q}]\n", "plain-cmd")

# ---- G. package require variants
G = [("g-req-core", "package require tcl::chan::core\n::tcl::chan::core create ::O\n"),
     ("g-req-events", "package require tcl::chan::events\n::tcl::chan::events create ::O\n"),
     ("g-req-events-uses-core", "package require tcl::chan::events\n::tcl::chan::core create ::O\n"),
     ("g-req-core-uses-events", "package require tcl::chan::core\n::tcl::chan::events create ::O\n"),
     ("g-req-xform", "package require tcl::transform::core\n::tcl::transform::core create ::O\n"),
     ("g-req-virtchannel_core", "package require virtchannel_core\n::tcl::chan::core create ::O\n"),
     ("g-req-virtchannel_core-ev", "package require virtchannel_core\n::tcl::chan::events create ::O\n"),
     ("g-req-virtchannel_core-xf", "package require virtchannel_core\n::tcl::transform::core create ::O\n"),
     ("g-req-pinned", "package require tcl::chan::core 1.1\n::tcl::chan::core create ::O\n"),
     ("g-req-pinned-range", "package require tcl::chan::events 1.0-2\n::tcl::chan::events create ::O\n"),
     ("g-req-pinned-bad", "package require tcl::chan::core 7\n::tcl::chan::core create ::O\n"),
     ("g-req-exact", "package require -exact tcl::chan::core 1.1\n::tcl::chan::core create ::O\n"),
     ("g-req-catch", "catch {package require tcl::chan::core}\n::tcl::chan::core create ::O\n"),
     ("g-req-catch-if", "if {[catch {package require tcl::chan::core} e]} {puts $e; return}\n::tcl::chan::core create ::O\n"),
     ("g-req-none", "::tcl::chan::core create ::O\n"),
     ("g-req-none-new", "::tcl::chan::events new\n"),
     ("g-req-in-proc", "proc go {} {\n    package require tcl::chan::core\n    ::tcl::chan::core create ::O\n}\ngo\n"),
     ("g-req-after-use", "catch {::tcl::chan::core create ::O0}\npackage require tcl::chan::core\n::tcl::chan::core create ::O\n"),
     ("g-req-unrelated", "package require Tcl 8.5\n::tcl::chan::core create ::O\n"),
     ("g-req-wrong-pkg", "package require tcl::chan::nosuch\n::tcl::chan::core create ::O\n"),
     ("g-req-tcloo", "package require TclOO\npackage require tcl::chan::core\n::tcl::chan::core create ::O\n"),
     ("g-req-tcl-oo", "package require tcl::oo\npackage require tcl::chan::core\n::tcl::chan::core create ::O\n"),
     ("g-req-ns-eval", "namespace eval ns {\n    package require tcl::chan::core\n    ::tcl::chan::core create ::O\n}\n"),
     ("g-req-uppercase", "package require TCL::CHAN::CORE\n::tcl::chan::core create ::O\n"),
     ("g-req-ifneeded", "package ifneeded tcl::chan::core 1.1 {}\n::tcl::chan::core create ::O\n"),
     ("g-req-all-three-reordered", "package require tcl::transform::core\npackage require tcl::chan::events\n::tcl::chan::events create ::O\n::tcl::transform::core create ::P\n"),
     ("g-req-vcompat", "package require virtchannel_base\n::tcl::chan::core create ::O\n"),
     ("g-req-transform-pkg", "package require virtchannel_transform\n::tcl::transform::core create ::O\n"),
     ("g-req-source-style", "source [file join [file dirname [info script]] none.tcl]\n::tcl::chan::core create ::O\n"),
     ]
for n, s in G:
    add(n, s, "pkg-require")

# ---- K. mixed / nearby Tcllib regression rows (the other misc_ext rows)
K = [
  ("k-md5", "package require md5\nputs [md5::md5 -hex abc]\n"),
  ("k-md5-bad", "package require md5\nmd5::md5\n"),
  ("k-sha1", "package require sha1\nputs [sha1::sha1 -hex abc]\n"),
  ("k-sha1-bad", "package require sha1\nsha1::sha1\n"),
  ("k-crc32", "package require crc32\nputs [crc::crc32 abc]\n"),
  ("k-base64", "package require base64\nputs [base64::encode abc]\n"),
  ("k-base64-bad", "package require base64\nbase64::encode\n"),
  ("k-base64-dec-bad", "package require base64\nbase64::decode a b c\n"),
  ("k-uuencode", "package require uuencode\nputs [uuencode::encode abc]\n"),
  ("k-struct-list", "package require struct::list\nputs [struct::list reverse {1 2 3}]\n"),
  ("k-struct-list-bad", "package require struct::list\nstruct::list reverse\n"),
  ("k-struct-set", "package require struct::set\nputs [struct::set union {a b} {b c}]\n"),
  ("k-struct-set-bad", "package require struct::set\nstruct::set union\n"),
  ("k-struct-stack", "package require struct::stack\nstruct::stack create ::s\n::s push 1\n"),
  ("k-struct-stack-new", "package require struct::stack\nstruct::stack s\ns push 1\n"),
  ("k-struct-queue", "package require struct::queue\nstruct::queue q\nq put 1\n"),
  ("k-struct-queue-bad", "package require struct::queue\nstruct::queue q\nq nosuch\n"),
  ("k-struct-tree", "package require struct::tree\nstruct::tree t\nt insert root end a\n"),
  ("k-struct-graph", "package require struct::graph\nstruct::graph g\ng node insert a\n"),
  ("k-cmdline", "package require cmdline\nputs [cmdline::getArgv0]\n"),
  ("k-textutil", "package require textutil\nputs [textutil::trim { a }]\n"),
  ("k-textutil-bad", "package require textutil\ntextutil::trim\n"),
  ("k-fileutil", "package require fileutil\nputs [fileutil::tempdir]\n"),
  ("k-fileutil-bad", "package require fileutil\nfileutil::cat\n"),
  ("k-lambda", "package require lambda\nputs [lambda {x} {return $x}]\n"),
  ("k-oo-meta", "package require oo::meta\noo::class create A\noo::meta::info A set x 1\n"),
  ("k-oo-util", "package require oo::util\noo::class create A\noo::define A method m {} {}\n"),
  ("k-tcl-chan-misc", "package require tcl::chan::cat\nputs [chan::cat]\n"),
  ("k-tcl-chan-fifo", "package require tcl::chan::fifo\nset f [tcl::chan::fifo]\nclose $f\n"),
  ("k-tcl-chan-fifo2", "package require tcl::chan::fifo2\nlassign [tcl::chan::fifo2] a b\nclose $a\nclose $b\n"),
  ("k-tcl-chan-memchan", "package require tcl::chan::memchan\nset c [tcl::chan::memchan]\nclose $c\n"),
  ("k-tcl-chan-string", "package require tcl::chan::string\nset c [tcl::chan::string abc]\nputs [read $c]\n"),
  ("k-tcl-chan-string-bad", "package require tcl::chan::string\ntcl::chan::string\n"),
  ("k-tcl-chan-string-bad2", "package require tcl::chan::string\ntcl::chan::string a b c\n"),
  ("k-tcl-chan-random", "package require tcl::chan::random\nset c [tcl::chan::random 1]\nclose $c\n"),
  ("k-tcl-chan-zero", "package require tcl::chan::zero\nset c [tcl::chan::zero]\nclose $c\n"),
  ("k-tcl-chan-variable", "package require tcl::chan::variable\nset v {}\nset c [tcl::chan::variable v]\nclose $c\n"),
  ("k-tcl-chan-textwindow", "package require tcl::chan::textwindow\nputs ok\n"),
  ("k-tcl-chan-events-alias", "package require tcl::chan::events\nputs [info commands ::tcl::chan::*]\n"),
  ("k-tcl-transform-base", "package require tcl::transform::base64\nputs ok\n"),
  ("k-tcl-transform-hex", "package require tcl::transform::hex\nputs ok\n"),
  ("k-tcl-transform-identity", "package require tcl::transform::identity\nputs ok\n"),
  ("k-tcl-transform-rot", "package require tcl::transform::rot\nputs ok\n"),
  ("k-tcl-transform-counter", "package require tcl::transform::counter\nputs ok\n"),
  ("k-tcl-transform-adler32", "package require tcl::transform::adler32\nputs ok\n"),
  ("k-tcl-transform-crc32", "package require tcl::transform::crc32\nputs ok\n"),
  ("k-tcl-transform-limitsize", "package require tcl::transform::limitsize\nputs ok\n"),
  ("k-tcl-transform-observe", "package require tcl::transform::observe\nputs ok\n"),
  ("k-tcl-transform-spacer", "package require tcl::transform::spacer\nputs ok\n"),
  ("k-tcl-transform-zlib", "package require tcl::transform::zlib\nputs ok\n"),
  ("k-tcl-transform-otp", "package require tcl::transform::otp\nputs ok\n"),
  ("k-tcl-transform-identity-new", "package require tcl::transform::identity\nset x [::tcl::transform::identity]\n"),
  ("k-tcl-transform-identity-class", "package require tcl::transform::identity\nputs [info object class [::tcl::transform::identity]]\n"),
  ("k-tcl-transform-rot-args", "package require tcl::transform::rot\nputs [::tcl::transform::rot 3]\n"),
  ("k-tcl-transform-hex-bad", "package require tcl::transform::hex\n::tcl::transform::hex a b c d\n"),
  ("k-tcl-transform-identity-sub", "package require tcl::transform::identity\noo::class create X {superclass ::tcl::transform::identity}\nX create ::x\n"),
  ("k-tcl-transform-core-via-identity", "package require tcl::transform::identity\n::tcl::transform::core create ::O\n"),
  ("k-chan-zero-new", "package require tcl::chan::cat\ntcl::chan::cat\n"),
  ("k-sample-oo-ctor", "package require tcl::chan::core\noo::class create H {\n    superclass ::tcl::chan::core\n    constructor {a b} {}\n}\nH create ::h 1 2\n"),
  ("k-mixed-both", "package require tcl::chan::core\npackage require md5\nputs [md5::md5 -hex [info object class [::tcl::chan::core new]]]\n"),
  ("k-all-registered-nearby", "package require tcl::chan::core\n::tcl::chan::core create ::a\n::tcl::chan::core create ::b\n::a destroy\n::b destroy\n"),
]
for n, s in K:
    add(n, s, "regression-nearby")

# ---- L. misc edge
add("l-empty-class-name-quoted", 'package require tcl::chan::core\n{::tcl::chan::core} create ::O\n', "edge")
add("l-class-via-var", 'package require tcl::chan::events\nset c ::tcl::chan::events\n$c create ::O\n$c new\n', "edge")
add("l-class-via-var-bad", 'package require tcl::chan::events\nset c ::tcl::chan::events\n$c frobnicate\n', "edge")
add("l-class-via-uplevel", 'package require tcl::chan::events\nuplevel #0 {::tcl::chan::events create ::O}\n', "edge")
add("l-eval-create", 'package require tcl::chan::events\neval {::tcl::chan::events create ::O}\n', "edge")
add("l-eval-create-args", 'package require tcl::chan::events\neval ::tcl::chan::events create ::O {}\n', "edge")
add("l-list-form", 'package require tcl::chan::events\nset cmd [list ::tcl::chan::events create ::O]\n{*}$cmd\n', "edge")
add("l-expand", 'package require tcl::chan::events\nset a {::O}\n::tcl::chan::events create {*}$a\n', "edge")
add("l-expand-extra", 'package require tcl::chan::events\nset a {::O x}\n::tcl::chan::events create {*}$a\n', "edge")
add("l-my-create", 'package require tcl::chan::events\noo::class create H {\n    superclass ::tcl::chan::events\n    method spawn {} { return [[self class] create ::child] }\n}\nputs [[H new] spawn]\n', "edge")
add("l-self-class-new", 'package require tcl::chan::events\noo::class create H {\n    superclass ::tcl::chan::events\n    method spawn {} { return [[self class] new] }\n}\nputs [[H new] spawn]\n', "edge")
add("l-oo-copy", 'package require tcl::chan::events\nset o [::tcl::chan::events new]\nset c [oo::copy $o ::cp]\n', "edge")
add("l-rename-class", 'package require tcl::chan::events\nrename ::tcl::chan::events ::EV\n::EV create ::O\n', "edge")
add("l-interp-alias", 'package require tcl::chan::events\ninterp alias {} mk {} ::tcl::chan::events create\nmk ::O\n', "edge")
add("l-defined-proc-shadow", 'proc ::tcl::chan::core {a} {return $a}\n::tcl::chan::core create\n', "edge")
add("l-user-class-same-name", 'oo::class create ::tcl::chan::core {\n    method hi {} {}\n}\n::tcl::chan::core create ::O\n::O hi\n', "edge")
add("l-user-class-same-name-nopkg-new", 'oo::class create ::tcl::chan::events {}\n::tcl::chan::events new\n', "edge")
add("l-user-class-2arg-ctor", 'oo::class create ::tcl::chan::events {\n    constructor {a b} {}\n}\n::tcl::chan::events create ::O 1 2\n', "edge")
add("l-user-class-2arg-ctor-missing", 'oo::class create ::tcl::chan::events {\n    constructor {a b} {}\n}\n::tcl::chan::events create ::O 1\n', "edge")
add("l-user-ns-proc", 'namespace eval tcl::chan {}\nproc tcl::chan::core {a} {return $a}\ntcl::chan::core x\n', "edge")
add("l-puts-class-name", 'package require tcl::chan::core\nputs [::tcl::chan::core]\n', "edge")
add("l-class-in-list", 'package require tcl::chan::core\nset l [list ::tcl::chan::core create]\n', "edge")
add("l-namespace-which", 'package require tcl::chan::core\nputs [namespace which ::tcl::chan::core]\n', "edge")
add("l-info-body-class", 'package require tcl::chan::core\ncatch {info body ::tcl::chan::core} e\nputs $e\n', "edge")
add("l-class-after-subst", 'package require tcl::chan::core\nputs [subst {[::tcl::chan::core create ::O]}]\n', "edge")
add("l-class-in-after", 'package require tcl::chan::core\nafter 0 {::tcl::chan::core create ::O}\nupdate\n', "edge")
add("l-class-in-trace", 'package require tcl::chan::core\ntrace add execution puts enter {::tcl::chan::core create ::O}\n', "edge")
add("l-oo-self-class", 'package require tcl::chan::core\noo::class create H {\n    superclass ::tcl::chan::core\n    constructor {} { puts [self class] }\n}\nH new\n', "edge")
add("l-oo-ctor-next-args", 'package require tcl::chan::events\noo::class create H {\n    superclass ::tcl::chan::events\n    constructor {a} { next }\n}\nH new 1\n', "edge")
add("l-oo-ctor-next-bad", 'package require tcl::chan::events\noo::class create H {\n    superclass ::tcl::chan::events\n    constructor {a} { next $a }\n}\nH new 1\n', "edge")
add("l-deep-chain", 'package require tcl::chan::events\noo::class create A {superclass ::tcl::chan::events}\noo::class create B {superclass A}\nB create ::b\n::b allow read\n::b watch ch read\n', "edge")
add("l-deep-chain-bad", 'package require tcl::chan::events\noo::class create A {superclass ::tcl::chan::events}\noo::class create B {superclass A}\nB create ::b\n::b allow read\n::b frob\n', "edge")
add("l-multi-super", 'package require tcl::chan::events\npackage require tcl::transform::core\noo::class create A {superclass ::tcl::chan::events ::tcl::transform::core}\nA create ::a\n', "edge")
add("l-destroy-class-then-use", 'package require tcl::chan::core\n::tcl::chan::core destroy\n::tcl::chan::core create ::O\n', "edge")


# ---- M. extra adversarial: typed instances, subclass inheritance, my/next
E = "package require tcl::chan::events\n"
add("m-create-inst-unknown", E + "set e [::tcl::chan::events create ::E1]\n$e nosuch\n", "inst-events")
add("m-create-inst-watch-short", E + "set e [::tcl::chan::events create ::E1]\n$e watch ch\n", "inst-events")
add("m-create-inst-ok", E + "set e [::tcl::chan::events create ::E1]\n$e allow read\n$e watch ch read\n$e finalize ch\n", "inst-events")
add("m-sub-inherit-allow", E + "oo::class create H {superclass ::tcl::chan::events}\nset h [H new]\n$h allow read\n$h watch ch read\n$h disallow read\n", "subclass")
add("m-sub-inherit-bad-arity", E + "oo::class create H {superclass ::tcl::chan::events}\nset h [H new]\n$h watch ch\n", "subclass")
add("m-sub-unknown-method", E + "oo::class create H {superclass ::tcl::chan::events}\nset h [H new]\n$h nosuch\n", "subclass")
add("m-sub-my-calls", E + "oo::class create H {\n    superclass ::tcl::chan::events\n    method go {} { my allow read; my disallow read; my finalize ch }\n}\n[H new] go\n", "subclass")
add("m-sub-my-bad", E + "oo::class create H {\n    superclass ::tcl::chan::events\n    method go {} { my nosuch }\n}\n[H new] go\n", "subclass")
add("m-sub-my-private", E + "oo::class create H {\n    superclass ::tcl::chan::events\n    method go {} { my Allowance read 1 }\n}\n[H new] go\n", "subclass")
add("m-sub-next-watch", E + "oo::class create H {\n    superclass ::tcl::chan::events\n    method watch {c m} { next $c $m }\n}\n[H new] watch ch read\n", "subclass")
add("m-sub-define-watch", E + "oo::class create H {superclass ::tcl::chan::events}\noo::define H method watch {c m} { next $c $m }\n[H new] watch ch read\n", "subclass")
add("m-sub-ctor-args", E + "oo::class create H {\n    superclass ::tcl::chan::events\n    constructor {args} { next }\n}\nH new 1 2 3\n", "subclass")
add("m-sub-ctor-next-extra", E + "oo::class create H {\n    superclass ::tcl::chan::events\n    constructor {args} { next {*}$args }\n}\nH new 1\n", "subclass")
add("m-sub-variable", E + "oo::class create H {\n    superclass ::tcl::chan::events\n    variable cnt\n    method bump {} { incr cnt }\n}\nset h [H new]\n$h bump\n", "subclass")
add("m-sub-unexport", E + "oo::class create H {\n    superclass ::tcl::chan::events\n    unexport allow\n}\n[H new] allow read\n", "subclass")
add("m-sub-export", E + "oo::class create H {\n    superclass ::tcl::chan::events\n    export Update\n}\n[H new] Update\n", "subclass")
add("m-sub-destructor", E + "oo::class create H {\n    superclass ::tcl::chan::events\n    destructor { puts bye }\n}\n[H new] destroy\n", "subclass")
add("m-sub-self", E + "oo::class create H {\n    superclass ::tcl::chan::events\n    method me {} { return [self] }\n}\nputs [[H new] me]\n", "subclass")
add("m-sub-classmethod", E + "oo::class create H {\n    superclass ::tcl::chan::events\n    self method make {} { return [my new] }\n}\nputs [H make]\n", "subclass")
add("m-sub-metaclass", E + "oo::class create H {superclass ::tcl::chan::events}\nH create ::h1\nH create ::h2\nputs [info class instances H]\n", "subclass")
add("m-sub-sub-new", E + "oo::class create A {superclass ::tcl::chan::events}\noo::class create B {superclass A}\nputs [info class superclasses B]\nB new\n", "subclass")
add("m-mixin-events", E + "oo::class create H {\n    mixin ::tcl::chan::events\n}\nset h [H new]\n$h allow read\n", "mixin")
add("m-mixin-events-define", E + "oo::class create H\noo::define H mixin ::tcl::chan::events\n[H new] allow read\n", "mixin")
add("m-objdefine-mixin", E + "set o [oo::object new]\noo::objdefine $o mixin ::tcl::chan::events\n$o allow read\n", "mixin")
add("m-sub-xform-chan", "package require tcl::transform::core\noo::class create T {\n    superclass ::tcl::transform::core\n    method read {c d} { return $d }\n}\nT create ::t1\n::t1 finalize ch\n", "subclass")
add("m-sub-core-unknown-xform-m", "package require tcl::chan::core\noo::class create T {superclass ::tcl::chan::core}\nT new watch\n", "subclass")
add("m-core-new-chain", "package require tcl::chan::core\n[::tcl::chan::core new] destroy\n", "inst-core")
add("m-core-create-destroy-chain", "package require tcl::chan::core\n[::tcl::chan::core create ::Z] destroy\n", "inst-core")
add("m-events-new-then-chan-read", E + handler + "set h [H new]\nset ch [chan create {read write} $h]\nputs [read $ch 3]\nputs -nonewline $ch hi\nclose $ch\n", "chan-create")
add("m-events-unnamed-self-ref", E + "oo::class create H {\n    superclass ::tcl::chan::events\n    constructor {} { next; my allow read }\n}\nH new\n", "subclass")

with open(os.path.join(out, "MANIFEST.json"), "w") as m:
    json.dump({n: v[1] for n, v in F.items()}, m, indent=1)
for n, (s, c) in F.items():
    with open(os.path.join(out, n + ".tcl"), "w") as f:
        f.write(s)
print(len(F), "fixtures")
