# fixture 248: P-catq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_248 {} {set ::::n::v 3; catch "set ::out \$::::n::v" r; puts $r}
if {[catch {p_248} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_248@@
