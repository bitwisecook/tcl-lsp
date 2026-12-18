# fixture 311: P-evalq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_311 {} {set café 3; eval "puts \$café"}
if {[catch {p_311} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_311@@
