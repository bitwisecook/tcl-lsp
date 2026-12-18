# fixture 617: P-brace-arr
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_617 {} {set {a(x)} 1; if 1 "puts \${a(x)}"}
if {[catch {p_617} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_617@@
