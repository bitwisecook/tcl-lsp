# fixture 731: N-a3-1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_731 {} {set a:::b 3; puts [set a:::b]}
if {[catch {p_731} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_731@@
