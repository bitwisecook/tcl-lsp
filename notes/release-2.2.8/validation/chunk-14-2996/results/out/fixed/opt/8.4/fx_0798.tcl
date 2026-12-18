# fixture 798: E-dyn-array
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_798 {} {set arr(k) 3; puts [array get arr]}
if {[catch {p_798} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_798@@
