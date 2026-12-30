proc mk n {for {set i 0} {$i<$n} {incr i} {lappend l k$i $i}; return $l}
proc g {d n} {for {set i 0} {$i<2000} {incr i} {dict get $d k[expr {$i*7%$n}]}}
proc s {d n} {for {set i 0} {$i<2000} {incr i} {dict set d k[expr {$i*7%$n}] $i}}
proc b n {set d {}; for {set i 0} {$i<$n} {incr i} {dict set d k$i $i}; dict size $d}
foreach n {200 2000 20000} {set d [dict merge [mk $n]]; g $d $n; puts "$n get [format %.2f [expr {[lindex [time {g $d $n} 3] 0]/2000.0}]] set [format %.2f [expr {[lindex [time {s $d $n} 3] 0]/2000.0}]]"}
puts "build 20000: [expr {[lindex [time {b 20000}] 0]/1000}] ms"
