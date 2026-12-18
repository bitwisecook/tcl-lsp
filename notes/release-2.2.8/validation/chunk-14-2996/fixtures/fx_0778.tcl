# fixture 778: E-outer-read-in-proc-too
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_778 {} {set n::v 3; puts $n::v}
p_778
if {[catch {set x $n::v} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_778@@
