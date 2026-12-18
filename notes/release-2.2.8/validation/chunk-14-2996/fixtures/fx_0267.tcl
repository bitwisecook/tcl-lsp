# fixture 267: P-evalq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_267 {} {set م 3; eval "puts \$م"}
if {[catch {p_267} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_267@@
