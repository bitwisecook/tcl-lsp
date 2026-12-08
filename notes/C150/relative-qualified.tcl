namespace eval ::rel {variable q rootrel; variable a; array set a {k ak}}
namespace eval ::rel::sub {variable q subq}
namespace eval ::x {proc caller {} {::rootlink}}
namespace eval ::y {namespace eval rel {}; proc caller {} {::rootlink}}
proc ::rootlink {} {upvar 1 rel::q alias; return $alias}
namespace eval ::x {proc rd {} {set rel::q}}
set out {}
proc row {label script} {
    set code [catch {uplevel #0 $script} m]
    lappend ::out "$label: $code [list $m]"
}
row upvar-missing-child {::x::caller}
row upvar-empty-child {list [::y::caller] [info exists ::y::rel::q]}
row create-missing-child {namespace eval ::x {set rel::new N}}
row write-empty-child {namespace eval ::y {set rel::q W}; list $::rel::q [info exists ::y::rel::q]}
row create-empty-child {namespace eval ::y {set rel::fresh F}; list [info exists ::y::rel::fresh] [info exists ::rel::fresh]}
row element {namespace eval ::x {set rel::a(k)}}
row nested {namespace eval ::y {set rel::sub::q}}
row exists {list [namespace eval ::x {info exists rel::q}] [namespace eval ::y {info exists rel::q}]}
row proc-read {::x::rd}
row array {namespace eval ::x {array names rel::a}}
row upvar-zero {namespace eval ::x {upvar 0 rel::q lq; set lq}}
row unset {namespace eval ::x {unset rel::q}; info exists ::rel::q}
set out [join $out \n]
puts $out
