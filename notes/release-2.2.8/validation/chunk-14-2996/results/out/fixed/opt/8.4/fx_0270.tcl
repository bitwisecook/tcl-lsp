# fixture 270: P-catq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_270 {} {set م 3; catch "set ::out \$م" r; puts $r}
if {[catch {p_270} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_270@@
