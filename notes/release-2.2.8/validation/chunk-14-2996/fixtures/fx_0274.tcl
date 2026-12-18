# fixture 274: P-exprb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_274 {} {set م 3; puts [expr {$م + 1}]}
if {[catch {p_274} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_274@@
