# fixture 186: P-exprb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_186 {} {set a:: 3; puts [expr {$a:: + 1}]}
if {[catch {p_186} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_186@@
