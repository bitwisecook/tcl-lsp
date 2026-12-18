# fixture 664: S-sink-1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {c} {; if {$c} {puts 3}; return}
if {[catch {F 1; F 0} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_664@@
