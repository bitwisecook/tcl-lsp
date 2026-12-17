#!/usr/bin/env python3
"""Generate the part-2 adversarial fixtures into fx/*.tcl and fx/manifest.json.
Placeholders in bodies:  @S  -> format-%b site (builtin vs user oracle),  @T name -> call-site of command `name`.
`;# D ::a::b ?::c?`  tags a proc definition line as the definition of those origins.
"""
import json, re
from pathlib import Path
HERE = Path(__file__).resolve().parent
FX = {}
def add(name, body): 
    assert name not in FX, name
    FX[name] = body

LIB = '''namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
'''
def ns(n, body): return "namespace eval %s {\n%s\n}\n" % (n, body)

# ---- A: import basics
add("a01-exact-n", LIB + ns("n", "namespace import ::lib::format\n@S\n@T other") + "@S\n" + ns("m", "@S"))
add("a02-exact-global-nocollide", LIB + "namespace import ::lib::format\n@S\n" + ns("m", "@S"))
add("a03-exact-global-force", LIB + "namespace import -force ::lib::format\n@S\n" + ns("m", "@S"))
add("a04-glob-n", LIB + ns("n", "namespace import ::lib::*\n@S\n@T other\n@T priv"))
add("a05-glob-global-force", LIB + "namespace import -force ::lib::*\n@S\n@T other\n@T priv\n" + ns("m", "@S"))
add("a06-unexported-explicit", LIB + ns("n", "catch {namespace import ::lib::priv}\n@T priv\n@S"))
add("a07-nonexistent-source", LIB + ns("n", "catch {namespace import ::lib::nosuch}\n@T nosuch\n@S"))
add("a08-local-before-noforce", LIB + ns("n", "proc format args {return L} ;# D ::n::format\ncatch {namespace import ::lib::format}\n@S"))
add("a09-local-before-force", LIB + ns("n", "proc format args {return L} ;# D ::n::format\nnamespace import -force ::lib::format\n@S"))
add("a10-local-after-import", LIB + ns("n", "namespace import ::lib::format\nproc format args {return L} ;# D ::n::format\n@S"))
add("a11-relative-pattern", "namespace eval p {\n" + "    proc format args {return U} ;# D ::p::lib::format\n}\n" and
    "namespace eval p::lib {proc format args {return U} ;# D ::p::lib::format\n namespace export format}\nnamespace eval p {namespace import lib::format\n@S}\n@S\n")
add("a12-deep-ns", LIB + ns("a::b::c", "namespace import ::lib::format\n@S") + ns("a::b", "@S") + "@S\n")
add("a13-two-args", LIB + ns("n", "namespace import ::lib::format ::lib::other\n@S\n@T other"))
add("a14-glob-partial", LIB + ns("n", "namespace import ::lib::f*\n@S\n@T other"))
add("a15-glob-question", LIB + ns("n", "namespace import ::lib::?ormat\n@S"))
add("a16-glob-nomatch", LIB + ns("n", "catch {namespace import ::lib::z*}\n@S"))
add("a17-import-twice", LIB + ns("n", "namespace import ::lib::format\nnamespace import ::lib::format\n@S"))
add("a18-import-noargs", LIB + ns("n", "namespace import ::lib::format\nnamespace import\n@S"))
add("a19-import-force-dashdash", LIB + "namespace import -force -- ::lib::format\n@S\n")
add("a20-import-force-after-name", LIB + ns("n", "catch {namespace import ::lib::format -force}\n@S"))
add("a21-eval-list", LIB + "namespace eval n [list namespace import ::lib::format]\nnamespace eval n {@S}\n@S\n")
add("a22-eval-string", LIB + 'namespace eval n "namespace import ::lib::format"\nnamespace eval n {@S}\n@S\n')
add("a23-inscope", LIB + "namespace eval n {}\nnamespace inscope n {namespace import ::lib::format}\nnamespace eval n {@S}\n@S\n")
add("a24-var-pattern", LIB + "set pat ::lib::format\nnamespace eval n {namespace import $pat\n@S}\n@S\n")
add("a25-var-pattern-global", LIB + "set pat ::lib::format\nnamespace import -force $pat\n@S\n")
add("a26-import-builtin-ns", "namespace eval n {catch {namespace import ::tcl::mathfunc::*}\n@S}\n")
add("a27-import-from-global", "proc helper {} {return H} ;# D ::helper\nnamespace eval n {proc format args {return L} ;# D ::n::format\n namespace export format}\nnamespace eval n2 {namespace import ::n::format\n@S\n@T helper}\n")
add("a28-import-global-exports", "proc format2 args {return G} ;# D ::format2\nnamespace export format2\nnamespace eval n {namespace import ::format2\n@T format2\n@S}\n")
add("a29-lib-unexported-glob-force", LIB + "namespace import -force ::lib::*\n@T priv\n@T other\n")
add("a30-qualified-call-after-import", LIB + ns("n", "namespace import ::lib::format") + "namespace eval k {@T ::n::format\n@T ::lib::format}\n")

# ---- B: export
add("b01-import-before-export", "namespace eval lib {proc format args {return U} ;# D ::lib::format\n}\nnamespace eval n {catch {namespace import ::lib::format}\n@S}\nnamespace eval lib {namespace export format}\nnamespace eval n {catch {namespace import ::lib::format}\n@S}\n")
add("b02-export-clear", LIB + "namespace eval lib {namespace export -clear other}\n" + ns("n", "catch {namespace import ::lib::format}\n@S\ncatch {namespace import ::lib::other}\n@T other"))
add("b03-export-star", "namespace eval lib {proc format args {return U} ;# D ::lib::format\n proc priv args {return P} ;# D ::lib::priv\n namespace export *\n}\n" + ns("n", "namespace import ::lib::*\n@S\n@T priv"))
add("b04-export-after-import-keeps", LIB + ns("n", "namespace import ::lib::format") + "namespace eval lib {namespace export -clear}\n" + ns("n", "@S"))
add("b05-reexport", LIB + ns("n", "namespace import ::lib::format\nnamespace export format") + ns("m", "namespace import ::n::format\n@S\n@T other") + "@S\n")
add("b06-noreexport", LIB + ns("n", "namespace import ::lib::format") + ns("m", "catch {namespace import ::n::format}\n@S"))
add("b07-reexport-global-force", LIB + ns("n", "namespace import ::lib::format\nnamespace export format") + "namespace import -force ::n::format\n@S\n")
add("b08-export-nonexistent", LIB + "namespace eval lib {namespace export zzz}\n" + ns("n", "namespace import ::lib::z*\n@S"))
add("b09-export-pattern-late-proc", "namespace eval lib {namespace export f*}\nnamespace eval lib {proc format args {return U} ;# D ::lib::format\n}\n" + ns("n", "namespace import ::lib::format\n@S"))
add("b10-export-clear-then-glob", LIB + "namespace eval lib {namespace export -clear; namespace export other}\n" + ns("n", "namespace import -force ::lib::*\n@S\n@T other"))

# ---- C: source mutation after import
for mut_name, mut in [
    ("redefine", "namespace eval lib {proc format args {return U2}}"),
    ("rename-same-ns", "rename ::lib::format ::lib::fmt"),
    ("rename-global", "rename ::lib::format ::fmtg"),
    ("rename-other-ns", "namespace eval o {}\nrename ::lib::format ::o::format"),
    ("delete", "rename ::lib::format {}"),
    ("delete-then-redefine", "rename ::lib::format {}\nnamespace eval lib {proc format args {return U3} ;# D ::lib::format}"),
    ("rename-then-back", "rename ::lib::format ::lib::fmt\nrename ::lib::fmt ::lib::format"),
    ("rename-to-builtin-name", "rename ::lib::format ::lib::format2\nrename ::lib::other ::lib::format"),
]:
    add("c-" + mut_name + "-n", LIB + ns("n", "namespace import ::lib::format") + mut + "\n" + ns("n", "@S\n@T fmt\n@T format2") + "@S\n")
    add("c-" + mut_name + "-g", LIB + "namespace import -force ::lib::format\n" + mut + "\n@S\n" + ns("m", "@S"))
# transitive chains
add("c-chain-delete-root", LIB + ns("n", "namespace import ::lib::format\nnamespace export format") + ns("m", "namespace import ::n::format\nnamespace export format") + ns("k", "namespace import ::m::format\n@S") + "rename ::lib::format {}\n" + ns("k", "@S") + ns("m", "@S") + ns("n", "@S"))
add("c-chain-delete-mid", LIB + ns("n", "namespace import ::lib::format\nnamespace export format") + ns("m", "namespace import ::n::format\nnamespace export format") + ns("k", "namespace import ::m::format") + "rename ::n::format {}\n" + ns("k", "@S") + ns("m", "@S") + ns("n", "@S") + ns("lib", "@S"))
add("c-chain-rename-root", LIB + ns("n", "namespace import ::lib::format\nnamespace export format") + ns("m", "namespace import ::n::format\nnamespace export format") + "rename ::lib::format ::lib::fmt\n" + ns("m", "@S\n@T fmt") + ns("n", "@S"))
add("c-chain-rename-mid", LIB + ns("n", "namespace import ::lib::format\nnamespace export format") + ns("m", "namespace import ::n::format\nnamespace export format") + "rename ::n::format ::n::fmt\n" + ns("m", "@S") + ns("n", "@S\n@T fmt") + ns("lib", "@S"))
add("c-chain-global", LIB + ns("n", "namespace import ::lib::format\nnamespace export format") + "namespace import -force ::n::format\nrename ::n::format {}\n@S\n" + ns("lib", "@S"))
add("c-delete-importer", LIB + ns("n", "namespace import ::lib::format") + "rename ::n::format {}\n" + ns("n", "@S") + ns("lib", "@S") + "namespace eval n {namespace import ::lib::format\n@S}\n")
add("c-rename-importer", LIB + ns("n", "namespace import ::lib::format") + "rename ::n::format ::n::fmt2\n" + ns("n", "@S\n@T fmt2") + ns("lib", "@S"))
add("c-rename-importer-to-other-ns", LIB + ns("n", "namespace import ::lib::format") + "namespace eval q {}\nrename ::n::format ::q::format\n" + ns("n", "@S") + ns("q", "@S"))
add("c-rename-importer-to-global", LIB + ns("n", "namespace import ::lib::format") + "rename ::n::format ::fmtglobal\n" + ns("n", "@S") + "@T fmtglobal\n")
add("c-rename-builtin-away", "rename ::format ::fmt_builtin\n@S\n@T fmt_builtin\nproc format args {return U} ;# D ::format\n@S\n")
add("c-rename-builtin-then-restore", "rename ::format ::fmt_builtin\nrename ::fmt_builtin ::format\n@S\n")
add("c-delete-builtin", "rename ::format {}\n@S\n" + "namespace eval n {@S}\n")
add("c-delete-builtin-imp", LIB + "rename ::format {}\nnamespace import ::lib::format\n@S\nnamespace eval n {@S}\n")
add("c-shadow-global-user-format", "proc format args {return G} ;# D ::format\n@S\nnamespace eval n {@S}\nrename ::format {}\n@S\nnamespace eval n {@S}\n")
add("c-import-over-global-proc-force", "proc format args {return G} ;# D ::format\n" + LIB + "namespace import -force ::lib::format\n@S\nnamespace eval n {@S}\n")
add("c-import-over-global-proc-noforce", "proc format args {return G} ;# D ::format\n" + LIB + "catch {namespace import ::lib::format}\n@S\nnamespace eval n {@S}\n")
add("c-import-force-over-builtin-n", LIB + ns("n", "namespace import -force ::lib::format\n@S") + "@S\n" + ns("n", "rename format {}\n@S"))
add("c-redefine-source-as-builtin-alias", LIB + ns("n", "namespace import ::lib::format") + "interp alias {} ::lib::format {} ::format\n" + ns("n", "@S"))

# ---- D: forget
add("d01-forget-exact", LIB + ns("n", "namespace import ::lib::format\nnamespace forget ::lib::format\n@S"))
add("d02-forget-glob", LIB + ns("n", "namespace import ::lib::*\nnamespace forget ::lib::*\n@S\n@T other"))
add("d03-forget-glob-partial", LIB + ns("n", "namespace import ::lib::*\nnamespace forget ::lib::f*\n@S\n@T other"))
add("d04-forget-not-imported", LIB + ns("n", "catch {namespace forget ::lib::format}\n@S"))
add("d05-forget-global", LIB + "namespace import -force ::lib::format\nnamespace forget ::lib::format\n@S\n")
add("d06-forget-then-reimport", LIB + ns("n", "namespace import ::lib::format\nnamespace forget ::lib::format\nnamespace import ::lib::format\n@S"))
add("d07-forget-multiple", LIB + ns("n", "namespace import ::lib::*\nnamespace forget ::lib::format ::lib::other\n@S\n@T other"))
add("d08-forget-in-other-ns-noeffect", LIB + ns("n", "namespace import ::lib::format") + ns("m", "catch {namespace forget ::lib::format}") + ns("n", "@S"))
add("d09-forget-relative", LIB + ns("n", "namespace import ::lib::format") + "namespace eval n {namespace forget ::lib::format}\n" + ns("n", "@S"))
add("d10-forget-chain-mid", LIB + ns("n", "namespace import ::lib::format\nnamespace export format") + ns("m", "namespace import ::n::format") + ns("n", "namespace forget ::lib::format") + ns("m", "@S") + ns("n", "@S"))
add("d11-forget-then-local-proc", LIB + ns("n", "namespace import ::lib::format\nnamespace forget ::lib::format\nproc format args {return L} ;# D ::n::format\n@S"))
add("d12-forget-restores-builtin-global", LIB + "namespace import -force ::lib::format\nnamespace forget ::lib::format\n@S\n" + ns("n", "@S"))
add("d13-forget-after-source-delete", LIB + ns("n", "namespace import ::lib::format") + "rename ::lib::format {}\nnamespace eval n {catch {namespace forget ::lib::format}\n@S}\n")
add("d14-forget-wrong-ns-pattern", LIB + ns("n", "namespace import ::lib::format\ncatch {namespace forget ::other::format}\n@S"))
add("d15-forget-relative-pattern", LIB + ns("n", "namespace import ::lib::format\ncatch {namespace forget lib::format}\n@S"))

# ---- E: namespace delete
add("e01-delete-source", LIB + ns("n", "namespace import ::lib::format") + "namespace delete lib\n" + ns("n", "@S") + "@S\n")
add("e02-delete-source-qualified", LIB + ns("n", "namespace import ::lib::format") + "namespace delete ::lib\n" + ns("n", "@S"))
add("e03-delete-dest", LIB + ns("n", "namespace import ::lib::format\n@S") + "namespace delete n\n" + ns("n", "@S") + "@S\n")
add("e04-delete-dest-recreate-import", LIB + ns("n", "namespace import ::lib::format") + "namespace delete n\n" + ns("n", "@S"))
add("e05-delete-parent", LIB + "namespace eval a::b {namespace import ::lib::format\n@S}\nnamespace delete a\nnamespace eval a::b {@S}\n@S\n")
add("e06-delete-parent-of-source", "namespace eval a::lib {proc format args {return U} ;# D ::a::lib::format\n namespace export format}\nnamespace eval n {namespace import ::a::lib::format\n@S}\nnamespace delete ::a\nnamespace eval n {@S}\n")
add("e07-delete-child-only", "namespace eval a::b {proc format args {return U} ;# D ::a::b::format\n namespace export format}\nnamespace eval a {namespace import ::a::b::format\n@S}\nnamespace delete ::a::b\nnamespace eval a {@S}\n")
add("e08-delete-multiple", LIB + ns("n", "namespace import ::lib::format") + "namespace eval k {proc format args {return K} ;# D ::k::format\n}\nnamespace delete ::lib ::k\n" + ns("n", "@S") + ns("k", "@S"))
add("e09-delete-nonexistent-aborts", LIB + ns("n", "namespace import ::lib::format") + "catch {namespace delete ::nosuch ::lib}\n" + ns("n", "@S"))
add("e10-delete-recreate-with-proc", LIB + ns("n", "namespace import ::lib::format") + "namespace delete lib\nnamespace eval lib {proc format args {return U2} ;# D ::lib::format\n namespace export format}\n" + ns("n", "@S") + ns("lib", "@S"))
add("e11-delete-global-imported-source", LIB + "namespace import -force ::lib::format\nnamespace delete lib\n@S\n" + ns("m", "@S"))
add("e12-delete-sibling", LIB + ns("n", "namespace import ::lib::format") + "namespace eval s {proc format args {return S} ;# D ::s::format\n}\nnamespace delete s\n" + ns("n", "@S") + ns("s", "@S"))
add("e13-delete-in-proc-called", LIB + ns("n", "namespace import ::lib::format") + "proc killer {} {namespace delete ::lib} ;# D ::killer\nkiller\n" + ns("n", "@S"))
add("e14-delete-in-proc-never-called", LIB + ns("n", "namespace import ::lib::format") + "proc killer {} {namespace delete ::lib} ;# D ::killer\n" + ns("n", "@S"))
add("e15-delete-conditional-true", LIB + ns("n", "namespace import ::lib::format") + "if {1} {namespace delete ::lib}\n" + ns("n", "@S"))
add("e16-delete-conditional-false", LIB + ns("n", "namespace import ::lib::format") + "if {0} {namespace delete ::lib}\n" + ns("n", "@S"))
add("e17-delete-conditional-dynamic", LIB + ns("n", "namespace import ::lib::format") + "set x [expr {[clock seconds] > 0}]\nif {$x} {namespace delete ::lib}\n" + ns("n", "@S"))
add("e18-delete-catch", LIB + ns("n", "namespace import ::lib::format") + "catch {namespace delete ::lib}\n" + ns("n", "@S"))
add("e19-delete-after-forget", LIB + ns("n", "namespace import ::lib::format\nnamespace forget ::lib::format") + "namespace delete lib\n" + ns("n", "@S"))
add("e20-delete-rename-away-first", LIB + ns("n", "namespace import ::lib::format") + "rename ::lib::format ::fmtkeep\nnamespace delete lib\n" + ns("n", "@S") + "@T fmtkeep\n")
add("e21-delete-ns-with-local-shadow", LIB + "namespace eval n {proc format args {return L} ;# D ::n::format\n @S}\nnamespace delete n\nnamespace eval n {@S}\n@S\n")
add("e22-delete-nested-grandparent-imports", LIB + "namespace eval a::b::c {namespace import ::lib::format}\nnamespace eval a::b {@S}\nnamespace eval a::b::c {@S}\nnamespace delete ::a::b\nnamespace eval a::b::c {@S}\n")
add("e23-delete-ns-then-global-import", LIB + "namespace delete lib\nnamespace import -force ::lib::format\n@S\n")
add("e24-delete-wildcard-arg", LIB + ns("n", "namespace import ::lib::format") + "catch {namespace delete l*}\n" + ns("n", "@S"))
add("e25-delete-var-arg", LIB + ns("n", "namespace import ::lib::format") + "set victim ::lib\nnamespace delete $victim\n" + ns("n", "@S"))
add("e26-delete-relative-from-eval", LIB + ns("n", "namespace import ::lib::format") + "namespace eval o {namespace delete ::lib}\n" + ns("n", "@S"))
add("e27-delete-global-ns-rel-name", "namespace eval n {proc format args {return L} ;# D ::n::format\n}\nnamespace eval m {catch {namespace delete n}}\nnamespace eval n {@S}\n")
add("e28-delete-other-rel-import-target", LIB + ns("n", "namespace import ::lib::format") + "namespace eval n {namespace delete ::lib}\n" + ns("n", "@S") + "@S\n")

# ---- F: namespace path
add("f01-path-basic", LIB + ns("n", "namespace path ::lib\n@S\n@T other\n@T priv"))
add("f02-path-then-import", LIB + ns("n", "namespace path ::lib\nnamespace import ::lib::format\n@S"))
add("f03-path-delete-path-ns", LIB + ns("n", "namespace path ::lib") + "namespace delete lib\n" + ns("n", "@S"))
add("f04-path-local-wins", LIB + ns("n", "namespace path ::lib\nproc format args {return L} ;# D ::n::format\n@S"))
add("f05-path-rename-source", LIB + ns("n", "namespace path ::lib") + "rename ::lib::format {}\n" + ns("n", "@S"))
add("f06-path-nonexistent", ns("n", "catch {namespace path ::nosuch}\n@S"))
add("f07-path-to-import-ns", LIB + ns("imp", "namespace import ::lib::format") + ns("n", "namespace path ::imp\n@S"))
add("f08-path-to-import-ns-forget", LIB + ns("imp", "namespace import ::lib::format") + ns("n", "namespace path ::imp") + ns("imp", "namespace forget ::lib::format") + ns("n", "@S"))
add("f09-path-reset", LIB + ns("n", "namespace path ::lib\n@S\nnamespace path {}\n@S"))
add("f10-path-chain-two", LIB + "namespace eval lib2 {proc format args {return U2} ;# D ::lib2::format\n}\n" + ns("n", "namespace path {::lib2 ::lib}\n@S"))
add("f11-path-then-delete-then-import", LIB + ns("n", "namespace path ::lib") + "namespace delete lib\nnamespace eval lib {proc format args {return U2} ;# D ::lib::format\n}\n" + ns("n", "@S"))
add("f12-path-global-import-wins-over-builtin", LIB + "namespace import -force ::lib::format\n" + ns("n", "namespace path ::\n@S"))

# ---- G: origin / info commands
add("g01-info-commands-guard", LIB + ns("n", "namespace import ::lib::format\nif {[llength [info commands ::n::format]]} {@S}\nif {[llength [info commands ::n::nosuch]]} {@S}"))
add("g02-info-commands-forget", LIB + ns("n", "namespace import ::lib::format\nnamespace forget ::lib::format\nif {[llength [info commands format]]} {@S}"))
add("g03-origin-direct", LIB + ns("n", "namespace import ::lib::format\nset o [namespace origin format]\n@S"))
add("g04-origin-then-call-var", LIB + ns("n", "namespace import ::lib::format\nset o [namespace origin format]\n$o %b 5\n@S"))
add("g05-info-procs-vs-commands", LIB + ns("n", "namespace import ::lib::format\nset p [info procs format]\n@S"))
add("g06-namespace-which", LIB + ns("n", "namespace import ::lib::format\nset w [namespace which format]\n@S"))
add("g07-namespace-which-after-delete", LIB + ns("n", "namespace import ::lib::format") + "namespace delete lib\n" + ns("n", "catch {namespace which format} w\n@S"))
add("g08-info-imports-style", LIB + ns("n", "namespace import ::lib::format\nset i [namespace import]\n@S"))

# ---- H: ensembles
add("h01-ensemble-map-imported", LIB + ns("n", "namespace import ::lib::format\nnamespace ensemble create -map {fmt format}\n@S\n@T n fmt"))
add("h02-ensemble-exports", "namespace eval e {proc format args {return E} ;# D ::e::format\n proc other args {return O} ;# D ::e::other\n namespace export format other\n namespace ensemble create}\nnamespace eval n {namespace import ::e::format}\nnamespace eval n {@S}\n@S\n")
add("h03-ensemble-map-builtin", "namespace eval e {namespace ensemble create -map {fmt ::format}}\n@S\n")
add("h04-ensemble-map-after-delete", LIB + "namespace eval e {namespace ensemble create -map {fmt ::lib::format}}\nnamespace delete lib\n@S\n")
add("h05-ensemble-in-ns-from-import", LIB + ns("n", "namespace import ::lib::*\nnamespace export format other\nnamespace ensemble create") + ns("m", "@S"))
add("h06-ensemble-unknown-subcmd", "namespace eval e {proc format args {return E} ;# D ::e::format\n namespace export format\n namespace ensemble create}\ncatch {e nosuch}\n@S\n")
add("h07-ensemble-then-delete-ns", "namespace eval e {proc format args {return E} ;# D ::e::format\n namespace export format\n namespace ensemble create}\nnamespace delete e\n@S\n")
add("h08-ensemble-prefix-map", LIB + "namespace eval n {namespace ensemble create -prefixes 0 -subcommands {format other} -namespace ::lib\n@S}\n")

# ---- I: qualified rename, hover/definition at old and new names
def rn(name, body): add("i-" + name, body)
rn("same-ns", "namespace eval n {proc foo {} {return F} ;# D ::n::foo ::n::bar\n}\nrename ::n::foo ::n::bar\n@T ::n::bar\n@T ::n::foo\nnamespace eval n {@T bar\n@T foo}\n")
rn("cross-ns", "namespace eval n {proc foo {} {return F} ;# D ::n::foo ::m::foo\n}\nnamespace eval m {}\nrename ::n::foo ::m::foo\n@T ::m::foo\n@T ::n::foo\nnamespace eval m {@T foo}\nnamespace eval n {@T foo}\n")
rn("to-global", "namespace eval n {proc foo {} {return F} ;# D ::n::foo ::foo\n}\nrename ::n::foo ::foo\n@T foo\n@T ::n::foo\nnamespace eval n {@T foo}\n")
rn("global-to-ns", "proc foo {} {return F} ;# D ::foo ::n::foo\nnamespace eval n {}\nrename ::foo ::n::foo\n@T foo\n@T ::n::foo\nnamespace eval n {@T foo}\n")
rn("delete", "namespace eval n {proc foo {} {return F} ;# D ::n::foo\n}\nrename ::n::foo {}\n@T ::n::foo\nnamespace eval n {@T foo}\n")
rn("chain", "namespace eval n {proc foo {} {return F} ;# D ::n::foo ::n::bar ::n::baz\n}\nrename ::n::foo ::n::bar\nrename ::n::bar ::n::baz\n@T ::n::baz\n@T ::n::bar\n@T ::n::foo\n")
rn("swap-away-and-back", "namespace eval n {proc foo {} {return F} ;# D ::n::foo ::n::bar\n}\nrename ::n::foo ::n::bar\nnamespace eval n {proc foo {} {return G} ;# D ::n::foo\n}\n@T ::n::foo\n@T ::n::bar\n")
rn("redefine-old-after-rename", "namespace eval n {proc foo {} {return F} ;# D ::n::foo ::n::bar\n}\nrename ::n::foo ::n::bar\nproc ::n::foo {} {return G} ;# D ::n::foo\n@T ::n::foo\n@T ::n::bar\n")
rn("relative-rename-in-eval", "namespace eval n {proc foo {} {return F} ;# D ::n::foo ::n::bar\n rename ::n::foo ::n::bar\n @T bar\n @T foo\n}\n@T ::n::bar\n")
rn("rename-in-proc-called", "namespace eval n {proc foo {} {return F} ;# D ::n::foo ::n::bar\n}\nproc doit {} {rename ::n::foo ::n::bar} ;# D ::doit\ndoit\n@T ::n::bar\n@T ::n::foo\n")
rn("rename-in-proc-uncalled", "namespace eval n {proc foo {} {return F} ;# D ::n::foo\n}\nproc doit {} {rename ::n::foo ::n::bar} ;# D ::doit\n@T ::n::bar\n@T ::n::foo\n")
rn("rename-conditional-true", "namespace eval n {proc foo {} {return F} ;# D ::n::foo ::n::bar\n}\nif {1} {rename ::n::foo ::n::bar}\n@T ::n::bar\n@T ::n::foo\n")
rn("rename-conditional-false", "namespace eval n {proc foo {} {return F} ;# D ::n::foo\n}\nif {0} {rename ::n::foo ::n::bar}\n@T ::n::bar\n@T ::n::foo\n")
rn("rename-over-existing", "namespace eval n {proc foo {} {return F} ;# D ::n::foo\n proc bar {} {return B} ;# D ::n::bar\n}\ncatch {rename ::n::foo ::n::bar}\n@T ::n::bar\n@T ::n::foo\n")
rn("rename-ns-missing-target", "namespace eval n {proc foo {} {return F} ;# D ::n::foo\n}\ncatch {rename ::n::foo ::nosuchns::bar}\n@T ::n::foo\n@T ::nosuchns::bar\n")
rn("rename-relative-names-global", "namespace eval n {proc foo {} {return F} ;# D ::n::foo ::n::bar\n}\nrename n::foo n::bar\n@T n::bar\n@T n::foo\n")
rn("rename-unqualified-global-proc", "proc foo {} {return F} ;# D ::foo ::bar\nrename foo bar\n@T bar\n@T foo\n")
rn("rename-qualified-then-ns-delete", "namespace eval n {proc foo {} {return F} ;# D ::n::foo ::m::bar\n}\nnamespace eval m {}\nrename ::n::foo ::m::bar\nnamespace delete n\n@T ::m::bar\n")
rn("rename-qualified-then-dest-delete", "namespace eval n {proc foo {} {return F} ;# D ::n::foo ::m::bar\n}\nnamespace eval m {}\nrename ::n::foo ::m::bar\nnamespace delete m\n@T ::m::bar\n@T ::n::foo\n")
rn("rename-builtin-qualified", "namespace eval n {}\nrename ::format ::n::format\n@S\nnamespace eval n {@S}\n@T ::n::format\n")
rn("rename-imported-qualified", LIB + ns("n", "namespace import ::lib::format") + "rename ::n::format ::n::fmt\n@T ::n::fmt\n@T ::n::format\n" + ns("n", "@T fmt\n@S"))
rn("rename-and-import-new-name", LIB + "rename ::lib::format ::lib::fmt\nnamespace eval lib {namespace export fmt}\nnamespace eval n {namespace import ::lib::fmt\n@T fmt\n@S}\n@T ::n::fmt\n")
rn("rename-deep", "namespace eval a::b {proc foo {} {return F} ;# D ::a::b::foo ::a::c::foo\n}\nnamespace eval a::c {}\nrename ::a::b::foo ::a::c::foo\n@T ::a::c::foo\n@T ::a::b::foo\nnamespace eval a::c {@T foo}\n")
rn("rename-loop-twice", "namespace eval n {proc foo {} {return F} ;# D ::n::foo ::n::bar\n}\nforeach i {1 2} {catch {rename ::n::foo ::n::bar}}\n@T ::n::bar\n@T ::n::foo\n")

# ---- J: composition / interactions
add("j01-proc-defined-before-import-called-after", LIB + ns("n", "proc go {} {return [format %b 5]} ;# D ::n::go\n@S\nnamespace import ::lib::format\n@S"))
add("j02-proc-body-site-after-import", LIB + ns("n", "namespace import ::lib::format\nproc go {} {@S} ;# D ::n::go\ngo"))
add("j03-proc-body-site-before-import-called-after", LIB + ns("n", "proc go {} {@S} ;# D ::n::go\nnamespace import ::lib::format\ngo"))
add("j04-proc-body-site-delete-between", LIB + ns("n", "namespace import ::lib::format\nproc go {} {@S} ;# D ::n::go\n") + "namespace delete lib\nn::go\n")
add("j05-import-in-proc", LIB + ns("n", "proc setup {} {namespace import ::lib::format} ;# D ::n::setup\nsetup\n@S"))
add("j06-import-in-proc-uncalled", LIB + ns("n", "proc setup {} {namespace import ::lib::format} ;# D ::n::setup\n@S"))
add("j07-import-in-proc-eval-global", LIB + "proc setup {} {namespace eval ::n {namespace import ::lib::format}} ;# D ::setup\nsetup\nnamespace eval n {@S}\n")
add("j08-import-in-if-true", LIB + ns("n", "if {1} {namespace import ::lib::format}\n@S"))
add("j09-import-in-if-false", LIB + ns("n", "if {0} {namespace import ::lib::format}\n@S"))
add("j10-import-in-if-dynamic", LIB + ns("n", "if {[info exists ::tcl_version]} {namespace import ::lib::format}\n@S"))
add("j11-import-in-foreach", LIB + ns("n", "foreach p {::lib::format} {namespace import $p}\n@S"))
add("j12-import-in-catch", LIB + ns("n", "catch {namespace import ::lib::format}\n@S"))
add("j13-import-in-switch", LIB + ns("n", "switch -- 1 {1 {namespace import ::lib::format} default {}}\n@S"))
add("j14-import-in-try", LIB + ns("n", "try {namespace import ::lib::format} on error {} {}\n@S"))
add("j15-import-in-while-once", LIB + ns("n", "set i 0\nwhile {$i < 1} {namespace import ::lib::format; incr i}\n@S"))
add("j16-import-both-branches-diff", LIB + "namespace eval lib2 {proc format args {return U2} ;# D ::lib2::format\n namespace export format}\nset c [expr {[clock seconds] > 0}]\nnamespace eval n {if {$c} {namespace import ::lib::format} else {namespace import ::lib2::format}\n@S}\n")
add("j17-uplevel-import", LIB + "proc doit {} {uplevel #0 {namespace eval n {namespace import ::lib::format}}} ;# D ::doit\ndoit\nnamespace eval n {@S}\n")
add("j18-interp-alias-format", "interp alias {} ::myfmt {} ::format\n@T myfmt\nnamespace eval n {namespace import ::myfmt}\n@S\n")
add("j19-alias-as-import-source", "interp alias {} ::lib::format {} ::format\nnamespace eval lib {namespace export format}\nnamespace eval n {namespace import ::lib::format\n@S}\n")
add("j20-import-source-is-oo", "oo::class create C {method m {} {return 1}}\nnamespace eval n {proc format args {return L} ;# D ::n::format\n namespace export format}\nnamespace eval k {namespace import ::n::format\n@S}\n")
add("j21-import-then-class-same-name", LIB + "namespace eval n {namespace import ::lib::format}\noo::class create n::format {}\nnamespace eval n {@S}\n")
add("j22-two-importers-delete-one-source", LIB + ns("n", "namespace import ::lib::format") + ns("m", "namespace import ::lib::format") + "rename ::n::format {}\n" + ns("m", "@S") + ns("n", "@S"))
add("j23-import-same-name-two-libs-force", LIB + "namespace eval lib2 {proc format args {return U2} ;# D ::lib2::format\n namespace export format}\n" + ns("n", "namespace import ::lib::format\nnamespace import -force ::lib2::format\n@S\nnamespace forget ::lib2::format\n@S"))
add("j24-import-wild-then-delete-one", LIB + ns("n", "namespace import ::lib::*") + "rename ::lib::other {}\n" + ns("n", "@S\n@T other"))
add("j25-import-lib-into-lib2-chain-delete-end", LIB + "namespace eval lib2 {namespace import ::lib::format; namespace export format}\nnamespace eval n {namespace import ::lib2::format}\nnamespace delete lib2\n" + ns("n", "@S") + ns("lib", "@S"))
add("j26-importer-defines-proc-with-source-name-qualified", LIB + ns("n", "namespace import ::lib::format") + "proc ::n::format args {return L2} ;# D ::n::format\n" + ns("n", "@S") + ns("lib", "@S"))
add("j27-source-redefined-then-importer-forgets", LIB + ns("n", "namespace import ::lib::format") + "proc ::lib::format args {return U9} ;# D ::lib::format\nnamespace eval n {namespace forget ::lib::format}\nnamespace eval n {@S}\n")
add("j28-nested-eval-import", LIB + "namespace eval a {namespace eval b {namespace import ::lib::format\n@S}\n@S}\n@S\n")
add("j29-import-relative-from-parent", "namespace eval a {namespace eval b {proc format args {return U} ;# D ::a::b::format\n namespace export format}\nnamespace import b::format\n@S}\n@S\n")
add("j30-import-with-colons-global", LIB + "namespace import -force ::lib::format\n@T ::format\n@T ::lib::format\nnamespace eval n {@S}\n")
add("j31-source-script-file-order", LIB + "set f [info script]\nnamespace eval n {namespace import ::lib::format}\nnamespace delete ::lib\nnamespace eval lib {proc format args {return NEW} ;# D ::lib::format\n namespace export format}\nnamespace eval n {@S}\nnamespace eval n {namespace import -force ::lib::format\n@S}\n")
add("j32-rename-source-then-import-new", LIB + "rename ::lib::format ::lib::fmt\nnamespace eval lib {namespace export -clear fmt}\nnamespace eval n {namespace import ::lib::*\n@S\n@T fmt}\n")
add("j33-import-global-from-ns-then-delete-global-importers", LIB + "namespace import -force ::lib::*\nnamespace eval n {proc go {} {@S\n@T other}}\nn::go\nrename ::other {}\nn::go\n")
add("j34-parallel-names-prefix", LIB + ns("n", "namespace import ::lib::format") + ns("n2", "@S") + ns("nn", "@S") + ns("n::inner", "@S"))
add("j35-delete-ns-substring-name", LIB + "namespace eval lib2 {namespace import ::lib::format}\nnamespace delete lib\nnamespace eval lib2 {@S}\n")
add("j36-delete-ns-prefix-sibling", LIB + "namespace eval lib::sub {namespace import ::lib::format\n@S}\nnamespace delete lib\nnamespace eval lib::sub {@S}\n")
add("j37-import-qualified-pattern-nested", "namespace eval a::b {proc format args {return U} ;# D ::a::b::format\n namespace export format}\nnamespace eval x::y {namespace import ::a::b::format\n@S}\nnamespace delete ::a::b\nnamespace eval x::y {@S}\n")
add("j38-force-global-then-delete-importer-ns-global-proc", "proc format args {return G} ;# D ::format\nnamespace eval lib {proc format args {return U} ;# D ::lib::format\n namespace export format}\nnamespace import -force ::lib::format\n@S\nnamespace delete lib\n@S\n")
add("j39-force-global-over-user-then-forget", "proc format args {return G} ;# D ::format\nnamespace eval lib {proc format args {return U} ;# D ::lib::format\n namespace export format}\nnamespace import -force ::lib::format\nnamespace forget ::lib::format\n@S\n")
add("j40-import-glob-force-over-builtin-and-delete-src-ns", LIB + "namespace import -force ::lib::*\nnamespace delete lib\n@S\n@T other\n")

import sys
NAV = "--nav" in sys.argv
def main():
    out = HERE / ("fx-nav" if NAV else "fx")
    out.mkdir(exist_ok=True)
    man = []
    for name, body in FX.items():
        sites = {}
        cnt = [0]
        def rep(m):
            cnt[0] += 1
            k = cnt[0]
            if m.group(0) == "@S":
                sites["S%d" % k] = {"kind": "S", "cmd": "format"}
                if NAV: return 'puts [join [list S%d [catch {format %%b 5} v] $v [catch {namespace origin format} o] $o] |]' % k
                return 'puts "S%d=[catch {format %%b 5} v]|$v|[catch {namespace origin format} o]|$o"' % k
            cmd, sub = m.group(1), m.group(2)
            sites["T%d" % k] = {"kind": "T", "cmd": cmd}
            call = "%s %s %%b 5" % (cmd, sub) if sub else cmd
            if NAV: return 'puts [join [list T%d [catch {%s} v] $v [catch {namespace origin %s} o] $o] |]' % (k, call, cmd)
            return 'puts "T%d=[catch {%s} v]|$v|[catch {namespace origin %s} o]|$o"' % (k, call, cmd)
        text = re.sub(r"@S|@T ([^\s{}\"]+)(?: ([^\s{}\"]+))?", rep, body)
        for i, ln in enumerate(text.split("\n"), 1):
            for sid in re.findall(r'puts (?:"|\[join \[list )([ST]\d+)[= ]', ln):
                sites[sid]["line1"] = i
        tags = {}
        for i, ln in enumerate(text.split("\n"), 1):
            m = re.search(r";# D (.*)$", ln)
            if m:
                for o in m.group(1).split():
                    tags.setdefault(o, i)
        (out / (name + ".tcl")).write_text(text if text.endswith("\n") else text + "\n")
        man.append({"name": name, "sites": sites, "tags": tags})
    (out / "manifest.json").write_text(json.dumps(man, indent=1))
    print(len(man), "fixtures,", sum(len(m["sites"]) for m in man), "sites")

main()
