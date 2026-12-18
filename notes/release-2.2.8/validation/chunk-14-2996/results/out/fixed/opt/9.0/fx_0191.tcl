# fixture 191: P-foreachq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_191 {} {set a:: 3; foreach e {1} "puts \$a::"}
if {[catch {p_191} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_191@@
