# fixture 886: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_886 {} {set مم 3; puts [subst "\$مم"]}
if {[catch {p_886} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_886@@
