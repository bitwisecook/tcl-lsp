# fixture 847: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_847 {} {set a 3; puts $aت}
if {[catch {p_847} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_847@@
