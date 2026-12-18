# fixture 547: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_547 {} {set café 3; if 1 "puts \$café-z"}
if {[catch {p_547} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_547@@
