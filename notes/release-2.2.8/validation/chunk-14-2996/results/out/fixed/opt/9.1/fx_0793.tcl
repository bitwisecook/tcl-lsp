# fixture 793: E-dyn-evalset2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_793 {} {set a:::b 3; eval "set y \$a:::b"; puts $y}
if {[catch {p_793} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_793@@
