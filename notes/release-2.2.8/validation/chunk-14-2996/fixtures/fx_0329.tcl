# fixture 329: P-ifb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_329 {} {set café 3; if 1 {puts $café}}
if {[catch {p_329} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_329@@
