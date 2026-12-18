# fixture 795: E-dyn-upvar-q
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_795 {} {set a:::b 3; upvar 0 a:::b y; puts $y}
if {[catch {p_795} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_795@@
