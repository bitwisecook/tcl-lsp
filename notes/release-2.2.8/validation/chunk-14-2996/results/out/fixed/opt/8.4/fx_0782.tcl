# fixture 782: E-outer-read-in-proc-too
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_782 {} {set م::a 3; puts $م::a}
p_782
if {[catch {set x $م::a} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_782@@
