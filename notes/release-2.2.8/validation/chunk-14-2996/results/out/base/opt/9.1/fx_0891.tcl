# fixture 891: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_891 {} {set a 3; puts $a数}
if {[catch {p_891} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_891@@
