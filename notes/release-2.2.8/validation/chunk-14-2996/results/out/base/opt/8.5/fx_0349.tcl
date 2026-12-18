# fixture 349: P-nest2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_349 {} {set 変数 3; eval "eval {puts \$変数}"}
if {[catch {p_349} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_349@@
