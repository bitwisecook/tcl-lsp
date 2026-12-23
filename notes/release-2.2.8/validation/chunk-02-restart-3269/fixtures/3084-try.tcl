proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
try {h {a b} 1} on error {} {}
puts $a
