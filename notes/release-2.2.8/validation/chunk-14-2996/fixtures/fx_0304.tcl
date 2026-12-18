# fixture 304: P-nest1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_304 {} {set متغير 3; puts "[subst "\$متغير"]"}
if {[catch {p_304} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_304@@
