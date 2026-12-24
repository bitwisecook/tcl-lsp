proc one {} { set a x; set b y; set n 9223372036854775807; eval {incr n 1}; return $n }
proc two {} { foreach {a b n} {x y 9223372036854775807} {break}; eval {incr n 1}; return $n }
proc three {} { set a x; set b y; set n 1; eval {incr n 2147483647}; return $n }
proc four {} { foreach {a b n} {x y 1} {break}; eval {incr n 2147483647}; return $n }
puts "[one] [two] [three] [four]"
