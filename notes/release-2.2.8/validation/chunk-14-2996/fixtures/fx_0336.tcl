# fixture 336: P-catq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_336 {} {set 変数 3; catch "set ::out \$変数" r; puts $r}
if {[catch {p_336} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_336@@
