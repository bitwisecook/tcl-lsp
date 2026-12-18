# fixture 42: P-nest3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_42 {} {set ::g 3; puts [eval "set r \$::g"]}
if {[catch {p_42} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_42@@
