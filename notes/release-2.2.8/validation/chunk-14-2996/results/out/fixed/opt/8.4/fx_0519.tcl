# fixture 519: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_519 {} {set a::b 3; if 1 "puts \$a::b,"}
if {[catch {p_519} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_519@@
