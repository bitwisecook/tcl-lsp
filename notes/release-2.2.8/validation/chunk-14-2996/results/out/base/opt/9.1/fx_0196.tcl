# fixture 196: P-nest3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_196 {} {set a:: 3; puts [eval "set r \$a::"]}
if {[catch {p_196} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_196@@
