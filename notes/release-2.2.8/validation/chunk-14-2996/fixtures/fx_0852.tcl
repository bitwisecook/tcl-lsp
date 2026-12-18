# fixture 852: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_852 {} {set š 3; if 1 "puts \$šx"}
if {[catch {p_852} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_852@@
