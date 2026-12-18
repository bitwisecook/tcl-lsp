# fixture 394: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_394 {} {set é 3; puts "<$é>"}
if {[catch {p_394} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_394@@
