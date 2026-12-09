proc show {label script} {
    set code [catch {uplevel #0 $script} res]
    puts "$label: [list $code $res]"
}
foreach n {f g h i j} {set ::${n}(k) global}
namespace eval ::x {foreach n {f g h i j} {variable $n; array set $n {k local}}}
upvar #0 ::x::f(k) fl
array unset ::x::f
show array-unset {list [namespace which -variable ::x::f] [array exists ::x::f]}
show array-unset-read {namespace eval ::x {set f(k)}}
upvar #0 ::x::g(k) gl
unset gl
show unset-through-alias {list [namespace which -variable ::x::g] [array exists ::x::g] [array names ::x::g]}
upvar #0 ::x::h(k) hl
unset ::x::h
array set ::x::h {k again}
unset ::x::h
show recreate-unset {list [namespace which -variable ::x::h]}
upvar #0 ::x::i(k) il
array unset ::x::i k
show array-unset-pattern {list [namespace which -variable ::x::i] [array exists ::x::i]}
proc p {} {upvar #0 ::x::j(k) jl; unset ::x::j; namespace which -variable ::x::j}
show proc-alias {p}
show proc-alias-after {namespace which -variable ::x::j}
