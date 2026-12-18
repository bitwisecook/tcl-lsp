# fixture 326: P-nest1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_326 {} {set café 3; puts "[subst "\$café"]"}
if {[catch {p_326} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_326@@
