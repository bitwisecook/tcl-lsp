# fixture 879: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_879 {} {set a 3; puts $á}
if {[catch {p_879} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_879@@
