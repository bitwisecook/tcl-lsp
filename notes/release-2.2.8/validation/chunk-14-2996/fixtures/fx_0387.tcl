# fixture 387: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_387 {} {set naïve 3; puts [expr "\$naïve + 1"]}
if {[catch {p_387} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_387@@
