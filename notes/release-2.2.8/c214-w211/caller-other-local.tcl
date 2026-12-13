proc G {} {uplevel 1 {set from 1}; set local 2; return ok}
proc outer {} {G; return $from}
puts [outer]
