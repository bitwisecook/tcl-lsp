# fixture 289: P-evalq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_289 {} {set متغير 3; eval "puts \$متغير"}
if {[catch {p_289} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_289@@
