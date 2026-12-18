# fixture 94: P-catq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_94 {} {set a:::b 3; catch "set ::out \$a:::b" r; puts $r}
if {[catch {p_94} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_94@@
