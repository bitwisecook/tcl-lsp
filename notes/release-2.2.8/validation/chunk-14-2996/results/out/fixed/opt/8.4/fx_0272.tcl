# fixture 272: P-substb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_272 {} {set م 3; puts [subst {$م}]}
if {[catch {p_272} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_272@@
