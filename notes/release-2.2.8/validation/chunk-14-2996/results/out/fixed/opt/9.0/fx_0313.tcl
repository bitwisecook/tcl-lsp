# fixture 313: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_313 {} {set café 3; uplevel 0 "puts \$café"}
if {[catch {p_313} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_313@@
