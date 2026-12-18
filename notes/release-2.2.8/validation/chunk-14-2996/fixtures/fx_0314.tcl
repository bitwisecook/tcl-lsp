# fixture 314: P-catq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_314 {} {set café 3; catch "set ::out \$café" r; puts $r}
if {[catch {p_314} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_314@@
