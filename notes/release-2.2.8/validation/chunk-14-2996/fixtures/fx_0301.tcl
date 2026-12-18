# fixture 301: P-foreachq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_301 {} {set متغير 3; foreach e {1} "puts \$متغير"}
if {[catch {p_301} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_301@@
