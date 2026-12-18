# fixture 43: P-ifb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_43 {} {set ::g 3; if 1 {puts $::g}}
if {[catch {p_43} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_43@@
