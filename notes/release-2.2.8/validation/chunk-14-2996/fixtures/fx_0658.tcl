# fixture 658: P-dollar-2colon
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_658 {} {set x 3; set ::x 4; if 1 "puts \$::x"}
if {[catch {p_658} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_658@@
