# fixture 198: P-setcmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_198 {} {set a:: 3; puts [set a::]}
if {[catch {p_198} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_198@@
