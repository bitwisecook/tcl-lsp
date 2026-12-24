### absbreak
proc f {n} {if {$n == 1} {::break}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
### retbreak
proc f {n} {if {$n == 1} {return -code continue}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {foreach i {1 2} {f 2; puts a}} m]$m
### evalbreak
proc f {n} {if {$n == 1} {catch {break} m; return $m}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
### trybreak
proc f {n} {foreach x {1} {if {$n == 1} {::break}}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
