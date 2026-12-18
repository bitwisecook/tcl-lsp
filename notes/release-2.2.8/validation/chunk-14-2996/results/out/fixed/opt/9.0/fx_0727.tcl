# fixture 727: N-var1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_727 {} {variable zz; set zz 3; if 1 "puts \$zz"}
if {[catch {p_727} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_727@@
