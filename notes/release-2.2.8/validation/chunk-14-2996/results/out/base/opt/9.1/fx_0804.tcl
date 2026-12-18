# fixture 804: E-dyn-catch-set
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_804 {} {set x 3; catch {unset x}; puts [info exists x]}
if {[catch {p_804} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_804@@
