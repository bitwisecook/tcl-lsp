proc p {y c} {set r [string length $y]; if {$c} {puts $r}; puts end}
p abc 1
p abc 0
