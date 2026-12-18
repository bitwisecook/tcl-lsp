# fixture 883: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_883 {} {set šł 3; puts $šł}
if {[catch {p_883} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_883@@
