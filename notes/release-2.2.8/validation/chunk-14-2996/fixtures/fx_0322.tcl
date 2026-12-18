# fixture 322: P-forq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_322 {} {set café 3; for {set i 0} {$i < 1} {incr i} "puts \$café"}
if {[catch {p_322} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_322@@
