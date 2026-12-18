# fixture 350: P-nest3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_350 {} {set 変数 3; puts [eval "set r \$変数"]}
if {[catch {p_350} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_350@@
