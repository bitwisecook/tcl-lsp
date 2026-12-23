proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
proc q {} {catch {h {a b} 1}; puts $a}
q
