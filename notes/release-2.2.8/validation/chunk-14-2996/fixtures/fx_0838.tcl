# fixture 838: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_838 {} {set م 3; puts [subst "\$مم"]}
if {[catch {p_838} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_838@@
