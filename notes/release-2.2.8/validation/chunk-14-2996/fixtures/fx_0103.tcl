# fixture 103: P-foreachq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_103 {} {set a:::b 3; foreach e {1} "puts \$a:::b"}
if {[catch {p_103} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_103@@
