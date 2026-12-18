# fixture 120: P-exprb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_120 {} {set a::::b 3; puts 4}
if {[catch {p_120} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_120@@
