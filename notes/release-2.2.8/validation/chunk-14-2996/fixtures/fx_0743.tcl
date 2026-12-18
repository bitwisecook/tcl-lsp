# fixture 743: N-a3-7
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_743 {} {set a:::b 3; set a::b 4; if 1 "puts \$a::b"}
if {[catch {p_743} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_743@@
