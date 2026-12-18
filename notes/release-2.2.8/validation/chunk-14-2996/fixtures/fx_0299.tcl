# fixture 299: P-whileq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_299 {} {set متغير 3; set i 0; while {$i < 1} "puts \$متغير; incr i"}
if {[catch {p_299} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_299@@
