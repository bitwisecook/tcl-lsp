proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
catch {try {error x} on return {} {h {a b} 1}}
puts $a
