# fixture 706: N-rel2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_706 {} {set a::b 3; if 1 "puts \$a::b"}
if {[catch {p_706} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_706@@
