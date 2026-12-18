# fixture 476: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_476 {} {set x 3; if 1 "puts \$x[expr 1]"}
if {[catch {p_476} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_476@@
