# fixture 419: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_419 {} {set a:::b:::c 3; if 1 "puts \$a:::b:::c"}
if {[catch {p_419} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_419@@
