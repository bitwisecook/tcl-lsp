# fixture 353: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_353 {} {set a1_b2 3; if 1 "puts \$a1_b2"}
if {[catch {p_353} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_353@@
