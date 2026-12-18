# fixture 255: P-whileq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_255 {} {set ::::n::v 3; set i 0; while {$i < 1} "puts \$::::n::v; incr i"}
if {[catch {p_255} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_255@@
