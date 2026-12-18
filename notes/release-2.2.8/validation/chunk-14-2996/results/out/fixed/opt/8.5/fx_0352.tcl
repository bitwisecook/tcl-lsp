# fixture 352: P-setcmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_352 {} {set 変数 3; puts [set 変数]}
if {[catch {p_352} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_352@@
