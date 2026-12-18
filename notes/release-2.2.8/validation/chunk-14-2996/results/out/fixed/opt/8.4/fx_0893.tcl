# fixture 893: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_893 {} {set x 3; eval {puts $x変}}
if {[catch {p_893} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_893@@
