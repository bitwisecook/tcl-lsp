# fixture 201: P-evalq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_201 {} {set :a 3; eval "puts \$:a"}
if {[catch {p_201} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_201@@
