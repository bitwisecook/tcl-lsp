# fixture 367: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_367 {} {set a::b::c 3; uplevel 0 "puts \$a::b::c"}
if {[catch {p_367} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_367@@
