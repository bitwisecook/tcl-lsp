# fixture 153: P-ifb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_153 {} {set ::a:::b 3; if 1 {puts $::a:::b}}
if {[catch {p_153} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_153@@
