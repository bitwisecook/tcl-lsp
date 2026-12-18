# fixture 91: P-evalq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_91 {} {set a:::b 3; eval "puts \$a:::b"}
if {[catch {p_91} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_91@@
