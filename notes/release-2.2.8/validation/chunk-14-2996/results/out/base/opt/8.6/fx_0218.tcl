# fixture 218: P-nest3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_218 {} {set :a 3; puts [eval "set r \$:a"]}
if {[catch {p_218} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_218@@
