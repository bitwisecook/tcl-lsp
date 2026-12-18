# fixture 343: P-whileq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_343 {} {set 変数 3; set i 0; while {$i < 1} "puts \$変数; incr i"}
if {[catch {p_343} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_343@@
