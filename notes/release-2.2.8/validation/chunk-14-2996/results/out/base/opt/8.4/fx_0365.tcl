# fixture 365: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_365 {} {set a::b::c 3; if 1 "puts \$a::b::c"}
if {[catch {p_365} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_365@@
