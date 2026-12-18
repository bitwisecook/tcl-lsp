# fixture 154: P-setcmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_154 {} {set ::a:::b 3; puts [set ::a:::b]}
if {[catch {p_154} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_154@@
