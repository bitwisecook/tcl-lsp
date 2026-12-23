proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
proc r n {upvar 1 $n v; puts $v}
catch {r a}
puts $a
