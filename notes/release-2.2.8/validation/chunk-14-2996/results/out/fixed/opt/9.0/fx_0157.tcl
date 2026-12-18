# fixture 157: P-evalq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_157 {} {set a: 3; eval "puts \$a:"}
if {[catch {p_157} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_157@@
