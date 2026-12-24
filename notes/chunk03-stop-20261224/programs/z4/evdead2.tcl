proc p {} {set s {set v 9; set v 8}; eval $s; return ok}
puts [p]
