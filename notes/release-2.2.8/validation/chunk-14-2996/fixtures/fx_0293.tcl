# fixture 293: P-catb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_293 {} {set متغير 3; catch {puts $متغير} r; puts "r=$r"}
if {[catch {p_293} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_293@@
