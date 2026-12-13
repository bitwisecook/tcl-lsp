proc G {} {uplevel 1 [list set from 1]}
proc outer {} {G; return $from}
puts [outer]
