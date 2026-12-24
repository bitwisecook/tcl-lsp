### q1
proc p {} { set b 1; foreach i {1 2} { if "0" break; puts $i } }
p
### q2
proc p {} { foreach i {1 2} { set b 1; if "\$b == 2" break; puts $i } }
p
### q3
proc p {} { set b 1; foreach i {1 2} { if "$b == 2" break
 puts $i } }
p
### q4
proc p {} { set b 1; switch $b {"2" break "1" {puts one}}; puts k }
p
### q5
proc p {} { set b 1; foreach i {1 2} { switch $b {
  2
  break
  1
  {puts one}
 }; puts k } }
p
### q6
proc p {} { set b 1; switch $b "2" return "1" {puts one}; puts k }
p
### q7
proc p {} { set b 1; if {$b == 1} "" else return; puts k }
p
### q8
proc p {} { set b 1; if {$b == 1} {puts u} else "return" ; puts k }
p
### q9
proc p {} { set b 1; if {$b == 2} "return"; puts k }
p
### q10
proc p {} { set b 1; if {$b == 2} \
  return
 puts k }
p
### q11
proc p {} { set b 1; if {$b == 2} then return; puts k }
p
### q12
proc p {} { set b 1; while {$b == 2} break; puts k }
p
### q13
proc p {} { set b 1; for {} {$b == 2} {} break; puts k }
p
### q14
proc p {} { set b 1; for {} {1} {incr b} return; puts k }
p
### q15
proc p {} { while 1 {return a; puts b; break}; puts k }
puts [p]
### q16
proc p {} { set b 1; if {$b == 2} return elseif {$b == 1} {puts w} else return; puts k }
p
### q17
proc p {} { set b x; switch -- $b x {puts 1} y return; puts k }
p
### q18
proc p {} { set b x; switch -- $b {a; return x {puts e}}; puts k }
p
### q19
proc p {} { set b 1; if {$b == 2} foo; puts k }
p
### q20
proc p {} { catch return; set b 1; catch {return; puts a} ; puts k }
p
### q21
proc p {} { set b 1; if {$b eq "x"} {return} {puts m}; puts k }
p
### q22
proc p {} { set b 1; if ($b==2) return; puts k }
p
### q23
proc p {} { set b 1; set c [if {$b == 2} return]; puts k$c }
p
### q24
proc p {} { set b 1; if {$b == 2} exit; if {$b == 2} [puts hi]; puts k }
p
### q25
proc p {} { set b 1; try {puts 1} finally break; puts k }
puts [catch {p} m]$m
### q26
proc p {} { return 1; if {1} break; puts k }
puts [catch {p} m]$m
### q27
proc p {} { return 1
 switch 2 {
 1 break
 } }
puts [catch {p} m]$m
### q28
proc p {} { set b 1; foreach i {1 2} { switch $b {
  "2"
  { break }
  "3" continue
  1 {puts one}
 }; puts k } }
p
