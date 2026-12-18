# fixture 169: P-foreachq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_169 {} {set a: 3; foreach e {1} "puts \$a:"}
if {[catch {p_169} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_169@@
