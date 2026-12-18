# fixture 187: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_187 {} {set a:: 3; puts [expr "\$a:: + 1"]}
if {[catch {p_187} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_187@@
