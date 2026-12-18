# fixture 278: P-forq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_278 {} {set م 3; for {set i 0} {$i < 1} {incr i} "puts \$م"}
if {[catch {p_278} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_278@@
