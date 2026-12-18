# tcl-dialect: tcl8.4
# fixture 401: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_401 {} {set a::م 3; if 1 "puts \$a::م"}
if {[catch {p_401} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_401@@
