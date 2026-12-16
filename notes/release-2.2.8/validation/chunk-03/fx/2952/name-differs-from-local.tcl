proc p {} { set n 40; set o 1; set name o; incr $name; return [list $n $o] }
puts [p]
