proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
puts $a
catch {h {a b} 1}
