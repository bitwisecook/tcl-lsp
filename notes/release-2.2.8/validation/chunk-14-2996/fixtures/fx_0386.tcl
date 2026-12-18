# fixture 386: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_386 {} {set naïve 3; puts [subst "\$naïve"]}
if {[catch {p_386} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_386@@
