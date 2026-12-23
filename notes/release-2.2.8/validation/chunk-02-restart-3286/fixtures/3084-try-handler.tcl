proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
catch {try {error x} on error {} {h {a b} 1}}
puts $a
