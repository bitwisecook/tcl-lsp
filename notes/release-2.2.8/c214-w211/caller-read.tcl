proc G {} {uplevel 1 {set from 1}}
proc outer {} {G; return $from}
puts [outer]
