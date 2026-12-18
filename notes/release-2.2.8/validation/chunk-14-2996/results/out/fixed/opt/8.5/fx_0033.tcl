# fixture 33: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_33 {} {set ::g 3; puts [expr "\$::g + 1"]}
if {[catch {p_33} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_33@@
