proc p_965 {} {set a::::b 3;puts $a::::b};if {[catch {p_965} r]} {puts "ERR: $r"} else {puts "OK: $r"};puts @@FXEND_965@@
