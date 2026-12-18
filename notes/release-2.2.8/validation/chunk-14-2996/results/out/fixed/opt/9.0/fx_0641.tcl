# fixture 641: P-esc-dollar-ev
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_641 {} {set x 3; eval "puts \\\$x"}
if {[catch {p_641} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_641@@
