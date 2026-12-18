# fixture 256: P-forq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_256 {} {set ::::n::v 3; for {set i 0} {$i < 1} {incr i} "puts \$::::n::v"}
if {[catch {p_256} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_256@@
