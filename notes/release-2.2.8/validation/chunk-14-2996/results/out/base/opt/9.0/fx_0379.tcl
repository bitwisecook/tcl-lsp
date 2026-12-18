# fixture 379: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_379 {} {set привет 3; uplevel 0 "puts \$привет"}
if {[catch {p_379} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_379@@
