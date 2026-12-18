# fixture 511: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_511 {} {set a::b 3; if 1 "puts \$a::b::z"}
if {[catch {p_511} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_511@@
