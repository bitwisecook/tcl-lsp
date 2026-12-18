# fixture 863: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_863 {} {set 数 3; puts $数}
if {[catch {p_863} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_863@@
