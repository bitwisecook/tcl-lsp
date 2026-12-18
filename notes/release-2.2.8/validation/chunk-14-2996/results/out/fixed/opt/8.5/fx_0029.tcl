# fixture 29: P-catb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_29 {} {set ::g 3; catch {puts $::g} r; puts "r=$r"}
if {[catch {p_29} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_29@@
