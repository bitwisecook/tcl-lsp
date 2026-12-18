# fixture 875: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_875 {} {set caf 3; puts $café}
if {[catch {p_875} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_875@@
