# fixture 563: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_563 {} {set café 3; if 1 "puts \$café_"}
if {[catch {p_563} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_563@@
