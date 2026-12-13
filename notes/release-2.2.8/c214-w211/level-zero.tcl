proc G {} {uplevel 0 {set from 1}; return ok}
puts [G]
