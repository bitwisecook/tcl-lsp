# fixture 713: N-abs1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_713 {} {set ::a::b 3; puts $::a::b}
if {[catch {p_713} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_713@@
