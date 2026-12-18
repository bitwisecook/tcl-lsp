# fixture 44: P-setcmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_44 {} {set ::g 3; puts [set ::g]}
if {[catch {p_44} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_44@@
