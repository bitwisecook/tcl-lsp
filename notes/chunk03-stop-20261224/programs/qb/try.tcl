proc p {} {set n {error e}; try $n on error n {puts $n}; puts $n}
puts [catch p r]$r
