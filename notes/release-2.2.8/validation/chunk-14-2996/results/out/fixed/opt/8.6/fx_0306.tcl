# fixture 306: P-nest3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_306 {} {set متغير 3; puts [eval "set r \$متغير"]}
if {[catch {p_306} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_306@@
