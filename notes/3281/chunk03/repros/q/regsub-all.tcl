proc p {} {set n abcb; regsub -all {b} $n X n; puts $n}
puts [catch p r]$r
