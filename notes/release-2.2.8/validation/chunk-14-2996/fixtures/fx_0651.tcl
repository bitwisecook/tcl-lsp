# fixture 651: P-esc-oct
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_651 {} {set x 3; if 1 "puts \044x"}
if {[catch {p_651} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_651@@
