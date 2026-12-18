# fixture 416: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_416 {} {set αβγ 3; puts [subst "\$αβγ"]}
if {[catch {p_416} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_416@@
