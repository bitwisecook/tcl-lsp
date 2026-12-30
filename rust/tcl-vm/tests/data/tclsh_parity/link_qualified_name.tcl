# `global`, `upvar` and `namespace upvar` with a qualified name on either side.
set errorCode NONE
proc r s {puts "$s => [catch {uplevel 1 $s} r] $r / $::errorCode"}
set g 1; set u 7
namespace eval ns {variable w 5; variable arr; array set arr {a 1}
 proc q {} {global w; r {set w}; global ns::w; r {set w}; r {set w 6}}
 proc q2 {} {global u; variable w; r {global ns::w}; r {global ::u}; r {set u}}}
namespace eval ns::in {variable z 3}
proc p {} {global ns::w; puts $w; set w 8; global ::ns::w; incr w; global ::g; r {set g}; global ns::in::z ::ns::arr; r {set z}; r {set arr(a)}; r {lsort [info vars]}; r {info locals}; r {set ns::w}}
p; ns::q; ns::q2
proc e1 {} {global nope::w}; r e1
proc e2 {} {global ::nope::w}; r e2
proc e3 {} {set w 1; global ns::w}; r e3
proc e5 {} {global ns::new; set new 4; set ::ns::new}; r e5
proc e6 {} {global ns::gone; info exists gone}; r e6; puts [info vars ns::*]
proc e7 {} {trace add variable w write x; global ns::w}; r e7
proc e8 {} {global :::ns:::w; set w}; r e8
proc e9 {} {global ns::; r {info locals}; r {lsort [info vars]}}; r e9
proc e10 {n} {global $n; set w}; r {e10 ns::w}
r {global ns::w}; r {set w}
r {uplevel #0 {global ::ns::w; info exists w}}
proc e11 {} {global ns::w; unset w; info exists ::ns::w}; r e11
proc e12 {} {set c global; $c ns::in::z; set z}; r e12
r {namespace upvar nope w a}; r {namespace upvar ::nope w a}; namespace eval ns {r {namespace upvar nope w a}}
r {namespace upvar nope}; r {namespace upvar ns w}; r {namespace upvar ns nope::x a}; r {namespace upvar ns w lq; set lq}
if {$tcl_version > 8.4} {proc e4 {} {global ns::a(b)}; r e4}
namespace delete ns; namespace eval ns {variable w 5; array set arr {a 1}}; set g 2
proc a {} {upvar #0 g ns::l; set ns::l}; r a; puts [set ns::l]
proc b {} {set x 1; upvar 0 x ns::m}; if {$tcl_version > 8.4} {r b}
proc c {} {upvar 0 ns::w k; incr k; upvar 0 ns::arr(a) j; append j z; list $k $j}; r c
proc d {} {variable ns::w; variable ns::nw 3; list $w $nw}; r d
proc e {} {append ns::w x; lappend ns::li q; incr ns::i; set ns::t 1; unset ns::t; list $ns::w $ns::li $ns::i [info exists ns::t] [info locals]}; r e
proc f {} {foreach ns::v {1 2} {}; lassign {1 2} ns::p ns::q; catch {error x} ns::c; list $ns::v $ns::p $ns::q $ns::c [info locals]}; r f
proc g {} {namespace upvar :: g ns::zz; set ns::zz}; r g
proc h {} {global ns::w ns::i; list $w $i [lsort [info vars]]}; r h
proc i {} {upvar #0 g nope::l}; r i
proc j {} {global ns::arr; list $arr(a) [array size arr]}; r j
proc k {} {array set ns::ar2 {x 1}; dict set ns::dd a 1; list $ns::ar2(x) $ns::dd [info locals]}; r k
