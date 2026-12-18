# fixture 741: N-a3-6
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_741 {} {set a:::b 3; set a::b 4; if 1 "puts \$a:::b; puts \$a::b"}
if {[catch {p_741} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_741@@
