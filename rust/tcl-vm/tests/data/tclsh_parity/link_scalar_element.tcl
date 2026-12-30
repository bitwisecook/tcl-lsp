# A link to an element of something that is not an array is refused.
proc r s {set ::errorCode NONE; puts "$s => [catch {uplevel 1 $s} r] $r / $::errorCode"}
set gs 1; array set ga {k 1}; namespace eval ns {variable s 2; variable a; array set a {k 1}}
proc a {} {r {upvar #0 gs(k) v}; r {lsort [info vars]}; r {set v 3}; r {upvar #0 ns::s(k) v}; r {upvar #0 ::gs(k) v}; r {upvar #0 ga(k) v}; r {upvar #0 gs(k) v}; r {set v}}
a
proc b {} {set l 1; array set m {q 1}; r {upvar 0 l(k) v}; r {upvar 0 m(k) v}; r {lsort [info vars]}; upvar 0 m(q) e; r {upvar 0 e(k) w}; upvar 0 l p; r {upvar 0 p(k) w}; upvar 0 m z; r {upvar 0 z(q) w; set w}; upvar 0 m(new) nn; r {upvar 0 nn(k) w}}
b
proc c {} {global gs; r {upvar 0 gs(k) v}; r {upvar 1 gs(k) v}}
c
proc d {} {r {upvar #0 new(k) v}; r {info exists v}; r {array exists ::new}; r {set v 1}; r {array get ::new}}
d
proc c2 {} {upvar 1 loc(k) v; set v 5}; proc c1 {} {set loc 1; r c2}; c1; proc c3 {} {r c2; r {array get loc}}; c3
proc e {} {global gs(k)}; r e
proc f {} {set l 1; r {upvar 0 l(k) l}; r {upvar 0 l(k) ns::x}; r {upvar 0 nope::l(k) v}; r {upvar 0 gs() v}; set {} 1; r {upvar 0 (x) v}}; f
if {$tcl_version >= 8.5} {
proc g {} {r {namespace upvar :: gs(k) v}; r {namespace upvar ns s(k) v}; r {namespace upvar ns a(k) v; set v}; r {namespace upvar :: ga(k) x gs(k) y}; r {set x}}; g
}
r {upvar #0 gs(k) top}; r {upvar 0 ga(k) top; set top}; r {upvar 0 gs(k) ns::t}
trace add variable gs {read write} {puts T;#}; r {upvar #0 gs(k) top}; proc h {} {r {upvar #0 gs(k) v}}; h
trace add variable und write {puts T;#}; proc i {} {r {upvar #0 und(k) v; set v 1}}; i
