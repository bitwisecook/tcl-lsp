# fixture 607: P-arr-nonasc-idx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_607 {} {set a(م) 1; if 1 "puts \$a(م)"}
if {[catch {p_607} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_607@@
