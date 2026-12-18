# fixture 49: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_49 {} {set ::a::b 3; uplevel 0 "puts \$::a::b"}
if {[catch {p_49} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_49@@
