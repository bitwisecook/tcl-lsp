proc a {n} {while {$n} {incr n -1}; set y 2}
proc b {n} {for {set i 0} {$i<3} {incr i} {set k 1}; set y 2}
proc c {n} {foreach i $n {set k 1}; set y 2; foreach j $n {set k 1}; pid a}
proc d {n} {while {$n} {incr n -1}; pid a; set z 1}
proc e {n} {foreach i $n {if {$i} break}; set y 2}
proc f {n} {foreach i $n {if {$i} {foreach j $n {set k 3}; pid a}}; set y 2}
proc g {n} {while {$n} {incr n -1}; if {$n} {pid a}; cd a}
proc h {n} {while {$n} {incr n -1}; return $n}
proc i {n} {while {$n} {incr n -1}; while {$n} {incr n -1}}
proc j {n} {if {$n} {while {$n} {incr n -1}; set k 1} else {while {$n} {incr n -1}}}
proc k {n} {pid a; for {cd a} {$n} {cd a} {cd a}}
proc l {n} {if {$n} {catch {pid a}}; for {set i 0} {$i<4} {incr i} {set j 1; pid a}}
