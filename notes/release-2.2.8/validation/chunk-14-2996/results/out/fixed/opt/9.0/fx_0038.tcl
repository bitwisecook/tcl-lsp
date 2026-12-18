# fixture 38: P-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_38 {} {set ::g 3; puts $::g}
if {[catch {p_38} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_38@@
