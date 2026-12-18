# fixture 541: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_541 {} {set م 3; if 1 "puts \$مx"}
if {[catch {p_541} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_541@@
