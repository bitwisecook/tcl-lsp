# fixture 108: P-nest3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_108 {} {set a:::b 3; puts [eval "set r \$a:::b"]}
if {[catch {p_108} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_108@@
