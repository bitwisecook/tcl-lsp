# fixture 36: P-forq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_36 {} {set ::g 3; for {set i 0} {$i < 1} {incr i} "puts \$::g"}
if {[catch {p_36} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_36@@
