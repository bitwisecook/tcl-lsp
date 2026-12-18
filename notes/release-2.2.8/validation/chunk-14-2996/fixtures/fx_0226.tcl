# fixture 226: P-catq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_226 {} {set a:b 3; catch "set ::out \$a:b" r; puts $r}
if {[catch {p_226} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_226@@
