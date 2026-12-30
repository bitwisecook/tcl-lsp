oo::class create C {method f {n {a 1}} {if {$n < 2} {return $a}; my f [expr {$n-1}] [expr {$a*$n}]}}
puts [[C new] f 5]
