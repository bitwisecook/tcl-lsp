### ar1
proc g {} {array set a {k v}; array for {k v} a {puts $k$v}}
g
### ar2
proc g {} {array set a {}; set k z; array for {k v} a {puts $k$v}; puts $k}
g
### ar3
proc g {} {array set a {x 1 y 2}; set n 0; array for {k v} a {incr n; if {$k eq "a"} {puts bad}; if {$n > 1} {puts two}}; puts $n}
g
