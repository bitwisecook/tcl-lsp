# fixture 82: P-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_82 {} {set a::b 3; puts $a::b}
if {[catch {p_82} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_82@@
