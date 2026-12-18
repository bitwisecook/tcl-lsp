# fixture 50: P-catq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_50 {} {set ::a::b 3; catch "set ::out \$::a::b" r; puts $r}
if {[catch {p_50} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_50@@
