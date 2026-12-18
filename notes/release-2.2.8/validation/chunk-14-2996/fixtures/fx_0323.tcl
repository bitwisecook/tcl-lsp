# fixture 323: P-foreachq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_323 {} {set café 3; foreach e {1} "puts \$café"}
if {[catch {p_323} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_323@@
