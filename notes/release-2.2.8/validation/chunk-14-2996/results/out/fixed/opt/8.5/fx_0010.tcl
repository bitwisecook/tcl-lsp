# fixture 10: P-exprb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_10 {} {set x 3; puts 4}
if {[catch {p_10} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_10@@
