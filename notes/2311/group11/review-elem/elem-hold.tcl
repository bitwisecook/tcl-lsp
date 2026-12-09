proc show {label script} {
    set code [catch {uplevel #0 $script} res]
    puts "$label: [list $code $res]"
}
# Codex's case: element alias, then the whole array is unset.
array set a {k global}
namespace eval ::x {variable a; array set a {k local}}
upvar #0 ::x::a(k) link
unset ::x::a
show elem-read {namespace eval ::x {set a(k)}}
show elem-which {namespace which -variable ::x::a}
show elem-exists {info exists ::x::a}
# Element alias, only the element unset.
array set b {k global}
namespace eval ::x {variable b; array set b {k local}}
upvar #0 ::x::b(k) blink
unset ::x::b(k)
show elemonly-read {namespace eval ::x {set b(k)}}
show elemonly-which {namespace which -variable ::x::b}
# Scalar alias, target unset (the #2311 hold).
set c global
namespace eval ::x {variable c local}
upvar #0 ::x::c clink
unset ::x::c
show scalar-read {namespace eval ::x {set c}}
show scalar-which {namespace which -variable ::x::c}
# Element alias whose array was never created in ::x.
array set d {k global}
upvar #0 ::x::d(k) dlink
show fresh-read {namespace eval ::x {set d(k)}}
show fresh-which {namespace which -variable ::x::d}
# Element alias, array unset, then the alias written again.
array set e {k global}
namespace eval ::x {variable e; array set e {k local}}
upvar #0 ::x::e(k) elink
unset ::x::e
show rewrite-set {set elink again}
show rewrite-read {namespace eval ::x {set e(k)}}
show rewrite-global {set ::e(k)}
