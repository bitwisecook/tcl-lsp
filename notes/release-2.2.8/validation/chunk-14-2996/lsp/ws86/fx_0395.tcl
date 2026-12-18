# tcl-dialect: tcl8.6
# fixture 395: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_395 {} {set 😀 3; if 1 "puts \$😀"}
if {[catch {p_395} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_395@@
