# fixture 47: P-evalq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_47 {} {set ::a::b 3; eval "puts \$::a::b"}
if {[catch {p_47} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_47@@
