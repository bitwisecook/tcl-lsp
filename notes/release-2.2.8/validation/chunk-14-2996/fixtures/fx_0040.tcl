# fixture 40: P-nest1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_40 {} {set ::g 3; puts "[subst "\$::g"]"}
if {[catch {p_40} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_40@@
