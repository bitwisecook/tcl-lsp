# fixture 184: P-substb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_184 {} {set a:: 3; puts [subst {$a::}]}
if {[catch {p_184} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_184@@
