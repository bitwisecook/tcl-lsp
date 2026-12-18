# fixture 151: P-nest2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_151 {} {set ::a:::b 3; eval "eval {puts \$::a:::b}"}
if {[catch {p_151} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_151@@
