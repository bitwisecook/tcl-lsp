# fixture 721: N-glob2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_721 {} {set ::g 3; puts $g}
if {[catch {p_721} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_721@@
