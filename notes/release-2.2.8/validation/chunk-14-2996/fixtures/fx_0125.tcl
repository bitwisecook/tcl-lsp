# fixture 125: P-foreachq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_125 {} {set a::::b 3; foreach e {1} "puts \$a::::b"}
if {[catch {p_125} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_125@@
