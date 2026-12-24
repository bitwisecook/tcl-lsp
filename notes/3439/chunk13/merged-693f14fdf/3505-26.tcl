proc f {n x} {
 if {$n == 0} {return $x|}
 return [f [expr {$n - 1}] $x\ ]
}
puts [f 3 a]
