# fixture 262: P-nest3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_262 {} {set ::::n::v 3; puts [eval "set r \$::::n::v"]}
if {[catch {p_262} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_262@@
