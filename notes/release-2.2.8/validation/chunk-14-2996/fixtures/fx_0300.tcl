# fixture 300: P-forq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_300 {} {set متغير 3; for {set i 0} {$i < 1} {incr i} "puts \$متغير"}
if {[catch {p_300} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_300@@
