# fixture 866: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_866 {} {set 変 3; puts [subst "\$変"]}
if {[catch {p_866} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_866@@
