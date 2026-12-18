# fixture 842: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_842 {} {set a 3; puts [subst "\$aم"]}
if {[catch {p_842} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_842@@
