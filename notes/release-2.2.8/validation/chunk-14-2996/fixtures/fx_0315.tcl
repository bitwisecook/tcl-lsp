# fixture 315: P-catb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_315 {} {set café 3; catch {puts $café} r; puts "r=$r"}
if {[catch {p_315} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_315@@
