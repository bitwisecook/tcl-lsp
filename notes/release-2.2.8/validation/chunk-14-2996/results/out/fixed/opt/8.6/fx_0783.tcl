# fixture 783: E-outer-direct
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_783 {} {set café::z 3; }
p_783
if {[catch {set x $café::z} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_783@@
