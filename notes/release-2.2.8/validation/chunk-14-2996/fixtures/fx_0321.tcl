# fixture 321: P-whileq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_321 {} {set café 3; set i 0; while {$i < 1} "puts \$café; incr i"}
if {[catch {p_321} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_321@@
