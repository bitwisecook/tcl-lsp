# fixture 534: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_534 {} {set م 3; if 1 "puts \$م(1)"}
if {[catch {p_534} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_534@@
