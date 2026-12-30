# Tcl 8.4 lets `global` and `upvar` link a name such as `ga(k)`: the link is a
# variable of that whole name, which no element access reaches.
proc r s {puts "$s => [catch {uplevel 1 $s} r] $r"}
array set ga {k 1}; set gs 5; namespace eval ns {variable x 1; variable arr; array set arr {q 2}}
proc a {} {global ga(k); r {set ga(k)}; r {info exists ga}; r {array exists ga}; r {lsort [info vars]}; r {info locals}; r {set ga(k) 2}; r {info locals}; r {set ga(z) 3}; r {array names ga}; r {unset ga(k)}; r {lsort [info vars]}}
r a; r {array get ga}; r {lsort [info vars ga*]}
proc d {} {global ns::arr(q); r {lsort [info vars]}; r {set arr(q)}; r {set arr(q) 9}; r {lsort [info vars]}}; r d; r {array get ns::arr}
proc e {} {global nope::arr(q)}; r e
proc f {} {set ga(k) 1; global ga(k); r {set ga(k)}}; r f
proc f2 {} {set ga 1; global ga(k); r {set ga}}; r f2
proc h {} {global gs ga(k); set gs}; r h
proc i {} {global ga(k) ga; r {array get ga}; r {lsort [info vars]}}; r i
proc i2 {} {global ga ga(k); r {array get ga}; r {lsort [info vars]}}; r i2
proc j {} {global ga(k); set n ga(k); r {set $n}; r {upvar 0 ga(k) v; set v}; r {lsort [info vars]}}; r j
proc k {} {global ga(k); foreach n [info vars] {r {info exists $n}; r {set $n}}}; r k
proc l {} {global ga(k); r {trace add variable ga(k) write x}; r {incr ga(k)}; r {append ga(k) 1}; r {lappend ga(m) 1}; r {array set ga {k 5}}; r {array get ga}}; r l
proc m {} {upvar #0 ga(k) ga(k); r {lsort [info vars]}; r {set ga(k)}}; r m
proc m2 {} {upvar #0 gs v(a); r {lsort [info vars]}; r {set v(a)}; r {set v(a) 3}; r {lsort [info vars]}}; r m2; r {set gs}
proc m3 {} {upvar #0 gs v(a); upvar #0 ga v; r {array get v}}; r m3
proc m4 {} {upvar #0 gs v(a); global {gs}; r {uplevel 1 {info exists gs}}}; r m4
proc n {} {variable ns::arr(q)}; r n
r {array get ga}; r {lsort [info vars g*]}
r {upvar #0 gs top(a)}; r {lsort [info vars top*]}; r {set top(a)}
r {upvar #0 gs ns::w(a)}; r {lsort [info vars ns::*]}
namespace eval ns {r {upvar #0 gs w(a)}; r {lsort [info vars ::ns::*]}; r {set w(a)}}
unset ga; set h 2
array set ga {k 1 l 2}
proc p1 {} {puts "global [catch {global ga(k)} m] $m"}; p1
proc p2 {} {puts "upvar0 [catch {upvar #0 h ga(k)} m] $m"}; p2
proc p3 {} {set a(z) 1; puts "upvar-arr [catch {upvar #0 h a(k)} m] $m"}; p3
proc p4 {} {global ga; puts "upvar-linked [catch {upvar #0 h ga(k)} m] $m"}; p4
proc p5 {} {puts "global-set [catch {global ga(k); set ga(k)} m] $m"}; p5
proc p6 {} {puts "global2 [catch {global ga(k) h; set h} m] $m"}; p6
namespace eval nq {variable w 5; proc q {} {puts "variable [catch {variable ga(k)} m] $m"}}; nq::q
if {$tcl_version < 8.5} {proc c {} {global gn(k); r {set gn(k) 7}; r {lsort [info vars]}; r {info exists ::gn}}; r c; r {array get gn}}
