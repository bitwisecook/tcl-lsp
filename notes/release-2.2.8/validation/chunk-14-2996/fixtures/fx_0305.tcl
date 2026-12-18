# fixture 305: P-nest2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_305 {} {set متغير 3; eval "eval {puts \$متغير}"}
if {[catch {p_305} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_305@@
