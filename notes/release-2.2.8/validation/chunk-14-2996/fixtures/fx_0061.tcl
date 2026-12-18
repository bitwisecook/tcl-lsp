# fixture 61: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_61 {} {set ::a::b 3; puts "<$::a::b>"}
if {[catch {p_61} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_61@@
