# fixture 770: E-outer-read-in-proc-too
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_770 {} {set ::g 3; puts $::g}
p_770
if {[catch {set x $::g} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_770@@
