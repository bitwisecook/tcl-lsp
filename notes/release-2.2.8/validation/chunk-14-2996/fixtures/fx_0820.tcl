# fixture 820: E-dyn-regsub
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_820 {} {set x 3; puts [regsub a banana "<$x>"]}
if {[catch {p_820} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_820@@
