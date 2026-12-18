# fixture 344: P-forq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_344 {} {set 変数 3; for {set i 0} {$i < 1} {incr i} "puts \$変数"}
if {[catch {p_344} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_344@@
