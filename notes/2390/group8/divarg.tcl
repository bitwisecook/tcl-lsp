proc p {a} {expr {1/0}; return [expr {$a + 1}]}
puts [p 5]
