# `array default` through links to elements, and the errors of `array default`
# and `const`.
if {$tcl_version >= 9} {
proc r s {set ::errorCode NONE; puts "$s => [catch {uplevel 1 $s} r] $r / $::errorCode"}
r {array default set b(x) 1}; r {array exists b}; r {info exists b(x)}; r {array names b}; r {info vars b}; r {info exists b}
set c(x) 1; r {array default set c(x) 1}; r {array default get c(x)}; r {array default exists c(x)}; r {array default unset c(x)}; r {array default exists c(no)}; r {array default unset c(no)}
set s 1; r {array default set s(x) 1}; r {array default get s(x)}; r {array default exists s(x)}; r {array default unset s(x)}
r {array default unset nope::x}; r {array default exists nope::x}
array default set a 1
proc p {} {upvar #0 a(x) e; array set o {}
 r {array default get e}; r {array default exists e}
 foreach s {{set e} {info exists e} {append e 1} {unset e} {set e} {lappend e 2} {unset e} {incr e 4} {unset e} {expr {$e+1}} {string cat $e} {dict get $e x} {llength $e} {info exists e} {array size ::a} {dict set e k v} {foreach q $e {}} {lassign $e z} {array get ::a} {catch {unset e}} {regsub 1 $e 2 e} {set e} {unset e} {unset e} {set ::a(x)} {lset e 0 5} {set e}} {r $s}
 array default unset ::a; r {set e}; r {unset e}; r {set e}; array default set ::a 9; r {set e}; r {uplevel 1 {set a(x)}}; unset ::a; r {set e}; r {set e 3}}
p
proc q {} {array default set l 2; upvar 0 l(k) m; r2 {set m}; r2 {incr m}; r2 {list $l(k) $m}}
proc r2 {s} {puts "$s => [catch {uplevel 1 $s} r] $r"}
q
proc t {n v} {upvar 1 $v z; list [info exists z] $z}; array default set tt D; puts [t 1 tt(q)]; puts [catch {t 1 tt(q)(w)} m]$m
proc tr {n e o} {puts "T $n,$e,$o"}; trace add variable tt(q) {read write} tr; puts [t 1 tt(q)]
namespace eval n {array default set na 4; upvar 0 na(x) lk}; puts [catch {set n::lk} m]$m
proc g {} {upvar #0 n::lk k; list [info exists k] $k}; puts [g]
r {array default get nosuch}; r {array default set nope::y 1}; r {array default get nope::y}; set zz 1; r {array default set zz 1}
unset -nocomplain s a b c k q
set s 1
r {const ca(x) 2}; proc cp {} {const ca(x) 2}; r cp; r {const s 2}; r {array set q {a 1}; const q 1}; r {const nope::x 1}; r {const k 1; const k 2}; r {set k 3}; r {unset k}; r {const (a) 1}; r {const nope::x(1) 1}; proc p2 {} {set v 1; const v 2}; r p2; proc p3 {} {const w 1; set w 2}; r p3
}
