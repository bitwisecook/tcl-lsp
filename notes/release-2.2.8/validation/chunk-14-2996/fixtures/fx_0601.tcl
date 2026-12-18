# fixture 601: P-arr-idx-sub
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_601 {} {set i 1; set v(1) q; if 1 "puts \$v([expr {\$i}])"}
if {[catch {p_601} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_601@@
