# fixture 723: N-glob3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_723 {} {global g; set g 3; if 1 "puts \$g"}
if {[catch {p_723} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_723@@
