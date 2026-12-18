# fixture 28: P-catq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_28 {} {set ::g 3; catch "set ::out \$::g" r; puts $r}
if {[catch {p_28} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_28@@
