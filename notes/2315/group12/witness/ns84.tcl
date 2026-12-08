puts [catch {namespace path} m]:$m
puts [catch {namespace upvar :: x y} m]:$m
