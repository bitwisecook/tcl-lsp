# fixture 553: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_553 {} {set café 3; if 1 "puts \$café("}
if {[catch {p_553} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_553@@
