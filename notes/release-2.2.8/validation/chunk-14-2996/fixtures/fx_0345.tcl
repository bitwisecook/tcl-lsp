# fixture 345: P-foreachq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_345 {} {set 変数 3; foreach e {1} "puts \$変数"}
if {[catch {p_345} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_345@@
