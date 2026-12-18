# fixture 333: P-evalq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_333 {} {set 変数 3; eval "puts \$変数"}
if {[catch {p_333} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_333@@
