# fixture 339: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_339 {} {set 変数 3; puts [subst "\$変数"]}
if {[catch {p_339} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_339@@
