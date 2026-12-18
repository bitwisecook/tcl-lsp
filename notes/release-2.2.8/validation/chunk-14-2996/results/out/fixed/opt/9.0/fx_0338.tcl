# fixture 338: P-substb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_338 {} {; puts [subst {$変数}]}
if {[catch {p_338} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_338@@
