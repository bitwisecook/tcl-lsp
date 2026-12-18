# fixture 207: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_207 {} {set :a 3; puts [subst "\$:a"]}
if {[catch {p_207} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_207@@
