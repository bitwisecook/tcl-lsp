proc f {} {set d(1) 5; set i 1; puts "v=[expr {$d($i) + 1}]"}
puts [catch {f} m]:$m
