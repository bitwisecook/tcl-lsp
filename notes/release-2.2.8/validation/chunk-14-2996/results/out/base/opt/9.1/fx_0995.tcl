# fixture 995: A-store-directread ::a:::b->a::b
proc p_995 {} {set ::a:::b 3; puts $a::b}
if {[catch {p_995} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_995@@
