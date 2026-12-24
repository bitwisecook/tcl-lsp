### a1
proc f {n acc} {if {$n == 0} {return $acc}; set d proc; $d f {n acc} {return new}; return [f [expr {$n-1}] $acc]}
puts [f 3 x]
### a2
proc f {n} {set d proc; $d f {n} {return new$n}; if {$n == 0} {return old}; f [expr {$n-1}]}
puts [f 3]
### a3
proc f {n} {set d rename; $d f g; proc f {n} {return new$n}; if {$n == 0} {return old}; f [expr {$n-1}]}
puts [f 3]
### a4
proc f {n} {proc f {n} {return new$n}; if {$n == 0} {return old}; f [expr {$n-1}]}
puts [f 3]
### a5
proc f {n} {set d f; proc $d {n} {return new$n}; if {$n == 0} {return old}; f [expr {$n-1}]}
puts [f 3]
### a6
proc f {n} {eval {proc f {n} {return new$n}}; if {$n == 0} {return old}; f [expr {$n-1}]}
puts [f 3]
