# fixture 276: P-exprn
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_276 {} {set م 3; puts [expr $م+1]}
if {[catch {p_276} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_276@@
