# fixture 193: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_193 {} {set a:: 3; puts "<$a::>"}
if {[catch {p_193} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_193@@
