proc f {} {set a(1) 2; incr a}; puts [catch f m]:$m; set a(1) 2; puts [catch {incr a} m]:$m
