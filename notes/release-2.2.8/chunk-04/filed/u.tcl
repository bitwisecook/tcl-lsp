### rec-exists
proc f {n} {if {$n == 0} {return [uplevel 1 {info exists k}]}; set k 1; set r [f [expr {$n-1}]]; return $r}
puts [f 1]
### rec-value
proc f {n} {if {$n == 0} {return [uplevel 1 {set k}]}; set k 7; set r [f [expr {$n-1}]]; return $r}
puts [catch {f 1} m]:$m
### rec-stmt
proc f {n} {if {$n == 0} {uplevel 1 {puts $k}; return}; set k 7; f [expr {$n-1}]; return}
puts [catch {f 1} m]:$m
### rec-upvar
proc f {n} {if {$n == 0} {upvar 1 k z; return $z}; set k 7; set r [f [expr {$n-1}]]; return $r}
puts [catch {f 1} m]:$m
### nonrec-exists
proc h {} {return [uplevel 1 {info exists k}]}
proc g {} {set k 1; set r [h]; return $r}
puts [g]
### nonrec-value
proc h {} {return [uplevel 1 {set k}]}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### mutual
proc f {n} {if {$n == 0} {return [uplevel 1 {set k}]}; return [g $n]}
proc g {n} {set k 7; set r [f [expr {$n-1}]]; return $r}
puts [catch {f 1} m]:$m
### nonrec-if
proc h {n} {if {$n == 0} {return [uplevel 1 {info exists k}]}; return no}
proc g {} {set k 1; set r [h 0]; return $r}
puts [g]
### rec-computed
proc f {n} {if {$n == 0} {return [uplevel 1 {info exists k}]}; set k [clock seconds]; set r [f [expr {$n-1}]]; return $r}
puts [f 1]
### rec-list
proc f {n} {if {$n == 0} {return [uplevel 1 [list info exists k]]}; set k 1; set r [f [expr {$n-1}]]; return $r}
puts [f 1]
