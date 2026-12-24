proc p {} {set n stdin; gets $n n; puts $n}
puts [catch p r]$r
