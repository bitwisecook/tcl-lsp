# fixture 680: S-sink-17
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {c} {; ; if {$c} "puts \$a:::b"; return}
if {[catch {F 1; F 0} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_680@@
