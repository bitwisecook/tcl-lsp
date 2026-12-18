# fixture 956: A-store-directread a:::b->::::a::b
proc p_956 {} {; puts $::::a::b}
if {[catch {p_956} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_956@@
