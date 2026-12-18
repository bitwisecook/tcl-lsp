# fixture 168: P-forq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_168 {} {set a: 3; for {set i 0} {$i < 1} {incr i} "puts \$a:"}
if {[catch {p_168} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_168@@
