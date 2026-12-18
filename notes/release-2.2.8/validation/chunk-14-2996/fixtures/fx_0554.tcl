# fixture 554: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_554 {} {set café 3; if 1 "puts \$café(1)"}
if {[catch {p_554} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_554@@
