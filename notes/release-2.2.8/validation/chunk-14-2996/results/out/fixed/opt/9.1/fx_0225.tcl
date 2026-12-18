# fixture 225: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_225 {} {set a:b 3; uplevel 0 "puts \$a:b"}
if {[catch {p_225} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_225@@
