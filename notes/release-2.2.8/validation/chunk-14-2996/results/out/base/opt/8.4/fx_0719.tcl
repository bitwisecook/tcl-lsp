# fixture 719: N-glob1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_719 {} {set ::g 3; if 1 "puts \$::g"}
if {[catch {p_719} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_719@@
