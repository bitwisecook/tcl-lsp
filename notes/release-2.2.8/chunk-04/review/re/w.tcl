### w1
proc f {n} {set c uplevel; if {$n == 0} {set k $n; dict for {a b} {level 1} {$c 1 {puts [info exists k]}}}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]$m
### w2
proc f {n} {set c uplevel; set k $n; if {$n == 0} {foreach a 1 {$c 1 {puts [info exists k]}}; return x}; f [expr {$n-1}]}
puts [catch {f 2} m]$m
### w3
proc f {n} {set k $n; if {$n == 0} {uplevel 1 {puts [info exists k]}; return x}; f [expr {$n-1}]}
puts [catch {f 2} m]$m
### w4
proc g {} {set c uplevel; $c 1 {puts [info exists k]}}
proc f {n} {set k $n; g; return x}
puts [catch {f 2} m]$m
