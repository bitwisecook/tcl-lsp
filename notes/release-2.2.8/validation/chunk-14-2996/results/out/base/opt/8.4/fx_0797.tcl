# fixture 797: E-dyn-info-locals
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_797 {} {set x 3; set y 4; puts [lsort [info locals]]}
if {[catch {p_797} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_797@@
