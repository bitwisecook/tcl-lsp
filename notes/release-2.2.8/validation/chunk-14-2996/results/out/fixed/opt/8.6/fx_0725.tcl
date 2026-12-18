# fixture 725: N-glob4
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_725 {} {global g; set g 3; puts $::g}
if {[catch {p_725} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_725@@
