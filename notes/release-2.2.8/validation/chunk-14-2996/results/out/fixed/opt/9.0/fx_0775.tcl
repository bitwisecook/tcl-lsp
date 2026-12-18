# fixture 775: E-outer-direct
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_775 {} {set n::v 3; }
p_775
if {[catch {set x $n::v} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_775@@
