# fixture 599: P-arr-3col
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_599 {} {set a:::b(k) 1; if 1 "puts \$a:::b(k)"}
if {[catch {p_599} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_599@@
