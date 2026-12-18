# fixture 802: E-dyn-lappend
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_802 {} {set x {}; lappend x 3; if 1 "puts \$x"}
if {[catch {p_802} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_802@@
