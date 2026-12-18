# fixture 123: P-whileq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_123 {} {set a::::b 3; set i 0; while {$i < 1} "puts \$a::::b; incr i"}
if {[catch {p_123} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_123@@
