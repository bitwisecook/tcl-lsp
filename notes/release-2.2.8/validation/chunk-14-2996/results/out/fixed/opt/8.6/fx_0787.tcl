# fixture 787: E-outer-direct
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_787 {} {set a::::b 3; }
p_787
if {[catch {set x $a::::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_787@@
