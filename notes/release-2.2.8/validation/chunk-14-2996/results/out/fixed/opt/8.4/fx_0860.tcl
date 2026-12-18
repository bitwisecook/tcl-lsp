# fixture 860: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_860 {} {set 数 3; if 1 "puts \$数"}
if {[catch {p_860} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_860@@
