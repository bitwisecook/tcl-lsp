# fixture 16: P-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_16 {} {set x 3; puts $x}
if {[catch {p_16} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_16@@
