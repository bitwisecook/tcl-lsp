# fixture 653: P-dollar-alone
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_653 {} {set x 3; if 1 "puts \$ x"}
if {[catch {p_653} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_653@@
