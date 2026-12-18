# fixture 292: P-catq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_292 {} {set متغير 3; catch "set ::out \$متغير" r; puts $r}
if {[catch {p_292} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_292@@
