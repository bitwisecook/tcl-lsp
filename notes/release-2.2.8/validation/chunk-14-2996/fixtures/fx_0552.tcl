# fixture 552: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_552 {} {set café 3; eval {puts $café::z}}
if {[catch {p_552} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_552@@
