# fixture 19: P-nest2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_19 {} {set x 3; eval "eval {puts \$x}"}
if {[catch {p_19} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_19@@
