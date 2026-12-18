# fixture 768: E-outer-quoted
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_768 {} {set ::g 3; }
p_768
if {[catch {if 1 "set x \$::g"} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_768@@
