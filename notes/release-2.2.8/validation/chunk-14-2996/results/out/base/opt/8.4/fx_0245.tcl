# fixture 245: P-evalq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_245 {} {set ::::n::v 3; eval "puts \$::::n::v"}
if {[catch {p_245} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_245@@
