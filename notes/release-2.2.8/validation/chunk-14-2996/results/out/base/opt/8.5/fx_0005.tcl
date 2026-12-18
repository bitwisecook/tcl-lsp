# fixture 5: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_5 {} {set x 3; uplevel 0 "puts \$x"}
if {[catch {p_5} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_5@@
