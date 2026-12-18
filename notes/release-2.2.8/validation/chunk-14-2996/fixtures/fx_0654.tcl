# fixture 654: P-dollar-dollar
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_654 {} {set x 3; set y x; if 1 "puts \$\$y"}
if {[catch {p_654} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_654@@
