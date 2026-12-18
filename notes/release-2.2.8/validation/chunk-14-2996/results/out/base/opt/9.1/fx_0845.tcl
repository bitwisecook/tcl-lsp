# fixture 845: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_845 {} {set a 3; eval {puts $aت}}
if {[catch {p_845} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_845@@
