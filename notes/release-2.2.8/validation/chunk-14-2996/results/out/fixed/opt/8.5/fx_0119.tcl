# fixture 119: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_119 {} {set a::::b 3; puts [subst "\$a::::b"]}
if {[catch {p_119} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_119@@
