# fixture 625: P-brace-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_625 {} {set {a b} 1; eval {puts ${a b}}}
if {[catch {p_625} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_625@@
