# fixture 20: P-nest3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_20 {} {set x 3; puts [eval "set r \$x"]}
if {[catch {p_20} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_20@@
