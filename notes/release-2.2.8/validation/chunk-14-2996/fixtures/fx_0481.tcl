# fixture 481: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_481 {} {set x 3; if 1 "puts \$xx"}
if {[catch {p_481} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_481@@
