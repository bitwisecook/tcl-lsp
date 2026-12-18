# fixture 516: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_516 {} {set a::b 3; if 1 "puts \$a::b[expr 1]"}
if {[catch {p_516} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_516@@
