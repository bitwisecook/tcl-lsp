# fixture 766: E-outer-read-in-proc-too
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_766 {} {set a::b::c 3; puts $a::b::c}
p_766
if {[catch {set x $a::b::c} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_766@@
