# fixture 161: P-catb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_161 {} {set a: 3; catch {puts $a:} r; puts "r=$r"}
if {[catch {p_161} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_161@@
