# fixture 149: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_149 {} {set ::a:::b 3; puts "<$::a:::b>"}
if {[catch {p_149} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_149@@
