# fixture 64: P-nest3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_64 {} {set ::a::b 3; puts [eval "set r \$::a::b"]}
if {[catch {p_64} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_64@@
