proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
catch {foreach i {1 2} {h {a b} $i}}
puts $a
