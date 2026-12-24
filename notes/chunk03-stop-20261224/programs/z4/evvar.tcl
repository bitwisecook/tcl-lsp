proc p {} {set s {set v 9}; eval $s; return $v}
puts [p]
