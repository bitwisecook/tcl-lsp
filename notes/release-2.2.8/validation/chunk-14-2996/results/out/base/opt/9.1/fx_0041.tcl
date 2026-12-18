# fixture 41: P-nest2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_41 {} {set ::g 3; eval "eval {puts \$::g}"}
if {[catch {p_41} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_41@@
