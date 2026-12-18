# fixture 529: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_529 {} {set م 3; if 1 "puts \$م:z"}
if {[catch {p_529} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_529@@
