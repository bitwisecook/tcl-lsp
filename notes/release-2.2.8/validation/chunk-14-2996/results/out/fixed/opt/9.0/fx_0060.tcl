# fixture 60: P-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_60 {} {set ::a::b 3; puts $::a::b}
if {[catch {p_60} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_60@@
