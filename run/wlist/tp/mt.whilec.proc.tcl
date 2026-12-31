package require msgcat; package require tcltest
proc ::pq {args} {return $args}
proc ::pn {args} {incr ::z; pq {*}$args}
proc ::pl {n} {set b $n; return $b}
proc ::pc {args} {catch {error $args}; return 1}
namespace eval ::nn {proc f {args} {variable cnt; incr cnt; return 0}; proc g {n} {upvar 1 $n v; return [info exists v]}; namespace export f}
proc ::sg {n} {uplevel 1 [list set $n 1]}
proc ::su {n args} {upvar 1 $n v; set v 1}
proc ::sr {s} {uplevel 1 $s}
proc ::su2 {n} {su $n; uplevel 1 [list set $n 2]}
proc ::uu {n} {upvar 1 $n v; set v 1}
set c [lindex $argv 0]; set z 0; set s {incr z}; set n puts; set q [list puts $c]
proc p {c s n q} {
set z 0
while {[catch [list tcltest::testConstraint $c 1]]} {if {[incr z]>2} break}
puts $b
}
p $c $s $n $q
