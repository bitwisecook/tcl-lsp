# fixture 360: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_360 {} {set a:b:c 3; eval {puts $a:b:c}}
if {[catch {p_360} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_360@@
