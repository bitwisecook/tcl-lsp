# fixture 892: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_892 {} {set x 3; if 1 "puts \$x変"}
if {[catch {p_892} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_892@@
