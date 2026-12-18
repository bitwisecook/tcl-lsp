# fixture 640: P-esc-dollar2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_640 {} {set x 3; puts "\$x"}
if {[catch {p_640} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_640@@
