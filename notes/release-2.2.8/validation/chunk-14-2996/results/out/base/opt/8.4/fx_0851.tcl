# fixture 851: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_851 {} {set š 3; puts $š}
if {[catch {p_851} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_851@@
