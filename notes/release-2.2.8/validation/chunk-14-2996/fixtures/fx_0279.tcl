# fixture 279: P-foreachq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_279 {} {set م 3; foreach e {1} "puts \$م"}
if {[catch {p_279} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_279@@
