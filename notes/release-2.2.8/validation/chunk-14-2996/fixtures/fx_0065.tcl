# fixture 65: P-ifb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_65 {} {set ::a::b 3; if 1 {puts $::a::b}}
if {[catch {p_65} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_65@@
