proc lb args {return $args}
proc m {} {expr {"[lb $"a b"]"}}
puts [m]
