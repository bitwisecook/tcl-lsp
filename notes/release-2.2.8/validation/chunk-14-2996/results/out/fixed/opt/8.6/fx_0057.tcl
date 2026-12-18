# fixture 57: P-whileq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_57 {} {set ::a::b 3; set i 0; while {$i < 1} "puts \$::a::b; incr i"}
if {[catch {p_57} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_57@@
