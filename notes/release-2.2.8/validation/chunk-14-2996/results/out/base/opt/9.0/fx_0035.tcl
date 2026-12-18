# fixture 35: P-whileq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_35 {} {set ::g 3; set i 0; while {$i < 1} "puts \$::g; incr i"}
if {[catch {p_35} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_35@@
