# fixture 318: P-exprb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_318 {} {set café 3; puts [expr {$café + 1}]}
if {[catch {p_318} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_318@@
