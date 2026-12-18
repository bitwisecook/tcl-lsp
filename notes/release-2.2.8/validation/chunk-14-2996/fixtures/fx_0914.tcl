# fixture 914: E-while-colonrun
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {} {set a: 3; set i 0; while {$i < 2} "incr i; puts \$a:"}
if {[catch {F} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_914@@
