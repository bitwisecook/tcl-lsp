# fixture 819: E-dyn-string-map
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_819 {} {set x 3; puts [string map [list a $x] banana]}
if {[catch {p_819} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_819@@
