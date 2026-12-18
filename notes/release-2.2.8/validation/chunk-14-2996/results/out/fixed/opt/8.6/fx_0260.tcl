# fixture 260: P-nest1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_260 {} {set ::::n::v 3; puts "[subst "\$::::n::v"]"}
if {[catch {p_260} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_260@@
