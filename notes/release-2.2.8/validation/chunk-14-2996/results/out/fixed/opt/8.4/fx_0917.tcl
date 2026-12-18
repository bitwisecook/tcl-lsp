# fixture 917: E-while-colonrun
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {} {set م 3; set i 0; while {$i < 2} "incr i; puts \$م"}
if {[catch {F} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_917@@
