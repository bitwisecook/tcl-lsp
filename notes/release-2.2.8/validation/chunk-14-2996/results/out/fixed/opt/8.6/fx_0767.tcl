# fixture 767: E-outer-direct
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_767 {} {set ::g 3; }
p_767
if {[catch {set x $::g} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_767@@
