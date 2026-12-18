# fixture 887: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_887 {} {set مم 3; puts $مم}
if {[catch {p_887} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_887@@
