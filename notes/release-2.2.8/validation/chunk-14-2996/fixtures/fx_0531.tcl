# fixture 531: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_531 {} {set م 3; if 1 "puts \$م::z"}
if {[catch {p_531} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_531@@
