# fixture 647: P-esc-nl
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_647 {} {set x 3; if 1 "puts \
\$x"}
if {[catch {p_647} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_647@@
