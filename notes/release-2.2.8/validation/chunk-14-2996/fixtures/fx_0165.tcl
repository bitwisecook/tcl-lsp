# fixture 165: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_165 {} {set a: 3; puts [expr "\$a: + 1"]}
if {[catch {p_165} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_165@@
