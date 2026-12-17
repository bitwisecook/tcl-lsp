proc p {l} {set r none; foreach c $l {if {$c || [set r $c]} {}}; puts $r}
p {1 1}
p {0 0}
p {1 0}
