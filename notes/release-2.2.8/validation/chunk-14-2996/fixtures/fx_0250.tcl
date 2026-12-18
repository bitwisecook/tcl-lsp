# fixture 250: P-substb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_250 {} {set ::::n::v 3; puts [subst {$::::n::v}]}
if {[catch {p_250} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_250@@
