proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
catch {while {1} {return}; h {a b} 1}
puts $a
