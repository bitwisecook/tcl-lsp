# fixture 835: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_835 {} {set م 3; puts $مت}
if {[catch {p_835} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_835@@
