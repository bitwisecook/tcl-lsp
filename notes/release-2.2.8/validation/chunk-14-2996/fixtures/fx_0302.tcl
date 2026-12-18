# fixture 302: P-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_302 {} {set متغير 3; puts $متغير}
if {[catch {p_302} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_302@@
