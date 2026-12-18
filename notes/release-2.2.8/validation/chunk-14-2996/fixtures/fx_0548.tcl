# fixture 548: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_548 {} {set café 3; eval {puts $café-z}}
if {[catch {p_548} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_548@@
