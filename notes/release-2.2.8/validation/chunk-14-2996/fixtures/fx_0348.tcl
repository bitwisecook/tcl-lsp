# fixture 348: P-nest1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_348 {} {set 変数 3; puts "[subst "\$変数"]"}
if {[catch {p_348} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_348@@
