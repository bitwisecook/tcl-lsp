# fixture 328: P-nest3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_328 {} {set café 3; puts [eval "set r \$café"]}
if {[catch {p_328} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_328@@
