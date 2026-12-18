# fixture 503: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_503 {} {set a:::b 3; if 1 "puts \$a:::b_"}
if {[catch {p_503} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_503@@
