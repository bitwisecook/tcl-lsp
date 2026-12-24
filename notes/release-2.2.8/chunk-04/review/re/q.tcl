### q1
proc g x {return $x}
proc f {p} {if {$p <= 0} {return $p}; set p 7; return [g [expr {$p-1}]]}
puts [f 3]
### q2
proc g x {return $x}
proc f {p} {if {$p <= 0} {return $p}; set p 7; return [g [string length $p]]}
puts [f 3]
### q3
proc f {p} {if {$p <= 0} {return $p}; set p 7; return [string length [expr {$p-1}]]}
puts [f 3]
### q4
proc g x {return $x}
proc f {p} {if {$p <= 0} {return $p}; set p 7; return [g $p]}
puts [f 3]
### q5
proc g x {return $x}
proc f {p} {if {$p <= 0} {return $p}; set p 7; puts [g [expr {$p-1}]]}
f 3
### q6
proc g x {return $x}
proc f {p} {if {$p <= 0} {return $p}; set p 7; return [expr {[g [expr {$p-1}]]}]}
puts [f 3]
### q7
proc g x {return $x}
proc f {p} {if {$p <= 0} {return $p}; set p 7; set r [g [expr {$p-1}]]; return $r}
puts [f 3]
