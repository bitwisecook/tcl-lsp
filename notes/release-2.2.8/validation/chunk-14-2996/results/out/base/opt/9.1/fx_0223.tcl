# fixture 223: P-evalq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_223 {} {set a:b 3; eval "puts \$a:b"}
if {[catch {p_223} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_223@@
