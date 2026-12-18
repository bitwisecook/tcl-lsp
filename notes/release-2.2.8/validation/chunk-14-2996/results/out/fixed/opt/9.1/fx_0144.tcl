# fixture 144: P-exprn
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_144 {} {set ::a:::b 3; puts [expr $::a:::b+1]}
if {[catch {p_144} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_144@@
