# fixture 257: P-foreachq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_257 {} {set ::::n::v 3; foreach e {1} "puts \$::::n::v"}
if {[catch {p_257} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_257@@
