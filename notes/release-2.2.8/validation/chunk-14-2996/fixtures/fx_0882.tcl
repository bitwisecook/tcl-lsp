# fixture 882: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_882 {} {set šł 3; puts [subst "\$šł"]}
if {[catch {p_882} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_882@@
