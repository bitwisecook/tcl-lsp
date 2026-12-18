# fixture 355: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_355 {} {set a1_b2 3; uplevel 0 "puts \$a1_b2"}
if {[catch {p_355} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_355@@
