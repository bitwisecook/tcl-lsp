# fixture 409: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_409 {} {set م::a 3; uplevel 0 "puts \$م::a"}
if {[catch {p_409} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_409@@
