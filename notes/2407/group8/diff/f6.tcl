proc a {} {set y 1; b y; return $y}
interp alias {} b {} setit
proc setit {name} {upvar 1 $name v; set v 5}
puts [a]
