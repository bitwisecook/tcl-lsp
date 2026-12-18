# fixture 397: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_397 {} {set 😀 3; uplevel 0 "puts \$😀"}
if {[catch {p_397} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_397@@
