# fixture 965: A-store-directread a::::b->a::::b
proc p_965 {} {; puts 3}
if {[catch {p_965} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_965@@
