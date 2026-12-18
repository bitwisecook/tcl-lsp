# fixture 21: P-ifb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_21 {} {set x 3; if 1 {puts $x}}
if {[catch {p_21} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_21@@
