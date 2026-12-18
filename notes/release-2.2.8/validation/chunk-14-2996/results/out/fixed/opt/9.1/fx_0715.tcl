# fixture 715: N-abs2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_715 {} {set ::a::b 3; if 1 "puts \$::a::b"}
if {[catch {p_715} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_715@@
