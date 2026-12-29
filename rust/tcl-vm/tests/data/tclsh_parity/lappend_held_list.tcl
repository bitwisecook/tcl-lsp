# `lappend` grows the list a variable alone holds, and copies one that is shared.
proc scalar {} {set l {a  b}; set kept $l; lappend l c; lappend l d; list $l $kept}
puts [scalar]
proc elem {} {set a(k) {a b}; set kept $a(k); lappend a(k) c; lappend a(k) d {e f}; list $a(k) $kept}
puts [elem]
proc result {} {set l {}; set r [lappend l a]; lappend l b; list $l $r}
puts [result]
proc itself {} {set l {a b}; lappend l $l; lappend l $l; lappend l; set l}
puts [itself]
proc text {} {set l {}; lappend l a; append l " b"; lappend l {}; append l " \{"; list [catch {lappend l c} m] $m $l}
puts [text]
proc comment {} {set l {}; lappend l #a; lappend l #b; string length $l; lappend l #c; set l}
puts [comment]
proc linked {} {upvar 1 g v h(k) e; lappend v a; lappend v b; lappend e a; lappend e b; list $v $e}
puts [linked]; puts $g,$h(k)
proc spread {} {set x {1 2}; lappend l {*}$x; lappend l {*}$x a; lappend b(1) {*}$x; lappend b(1) {*}$x; list $l $b(1)}
if {$tcl_version > 8.4} {puts [spread]}
proc iterate {} {set l {1 2}; foreach x $l {lappend l $x; lappend l $x}; set l}
puts [iterate]
proc trail args {lappend ::log $args}
proc traced {} {trace variable l w trail; lappend l a; lappend l b; trace vdelete l w trail; lappend l c; set l}
puts [traced]; puts $log
namespace eval n {variable v {}; proc p {} {variable v; lappend v 1; lappend v 2; lappend n::v 3; list $v}; puts [p]}
puts [list [catch {set s(1) x; lappend s y} m] $m]
puts [list [catch {set t x; lappend t(1) y} m] $m]
set name dyn; lappend $name a; lappend $name b; lappend ${name}s(1) a; lappend ${name}s(1) b; puts $dyn,$dyns(1)
