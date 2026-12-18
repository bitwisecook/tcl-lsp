# fixture 603: P-arr-idx-var
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_603 {} {set k {x y}; set a(x y) 7; if 1 "puts \$a(\$k)"}
if {[catch {p_603} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_603@@
