# fixture 190: P-forq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_190 {} {set a:: 3; for {set i 0} {$i < 1} {incr i} "puts \$a::"}
if {[catch {p_190} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_190@@
