# fixture 25: P-evalq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_25 {} {set ::g 3; eval "puts \$::g"}
if {[catch {p_25} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_25@@
