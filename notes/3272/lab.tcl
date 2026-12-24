proc nested {} { set n 41; set r [if {1} {set n 5}]; return "$n $r" }
proc computed {v} { set m 41; foreach $v {1 2} {}; return $m }
proc element {i} { set a(x) 1; upvar 0 a($i) k; set k 7; return $a(x) }
puts "[nested] [computed m] [element x]"
