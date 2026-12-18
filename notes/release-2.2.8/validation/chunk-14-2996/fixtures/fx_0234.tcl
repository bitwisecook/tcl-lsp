# fixture 234: P-forq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_234 {} {set a:b 3; for {set i 0} {$i < 1} {incr i} "puts \$a:b"}
if {[catch {p_234} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_234@@
