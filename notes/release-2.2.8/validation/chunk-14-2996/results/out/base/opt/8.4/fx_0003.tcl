# fixture 3: P-evalq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_3 {} {set x 3; eval "puts \$x"}
if {[catch {p_3} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_3@@
