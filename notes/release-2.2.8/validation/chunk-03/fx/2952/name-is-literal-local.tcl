proc p {} { set n 40; set name n; incr $name; return $n }
puts [p]
