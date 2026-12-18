# fixture 580: P-ifq-neighbour
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_580 {} {set x 3; set x.z 4; if 1 "puts \$x.z"}
if {[catch {p_580} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_580@@
