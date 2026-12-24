### quoted-cond
proc p {} { set b 1; foreach i {1 2} { if "$b == 2" break; puts $i } }
p
### quoted-cond-nl
proc p {} { set b 1; foreach i {1 2} { if "$b == 2" break
 puts $i } }
p
### swq
proc p {} { set b 1; switch $b {"2" return "1" {puts one}}; puts k }
p
### swnl
proc p {} {
    set b 1
    switch $b {
        2
            return
        1
            {puts one}
    }
    puts k
}
p
### swpat
proc p {} { set b 1; switch $b "2" return "1" {puts one}; puts k }
p
### whilecond
proc p {} { return ok; while {[incr w] < 3} { puts x } }
puts [catch p m]$m
### level
proc h {} {return [info level]}
proc f {n} {if {$n == 0} {return [h]}; return [f [expr {$n-1}]]}
puts [f 3]
### break
proc f {n} {if {$n == 0} {return -code break}; return [f [expr {$n-1}]]}
puts [catch {foreach i {1 2} {f 2; puts $i}} m]$m
### condglobal
set k 0
proc f {n} {if {$n == 2} {global k}; set k $n; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [f 2]$k
### alias
proc h {} {upvar 1 k k; info exists k}
interp alias {} hh {} h
proc f {n} {if {$n == 0} {return [hh]}; set k 1; return [f [expr {$n-1}]]}
puts <[f 3]>
### static
proc show {} {uplevel 1 {puts $k}}
proc q {} {set k 1; show}
proc r {} {set k 2; show}
q; r
### param
proc P {body} {uplevel 1 $body}
proc q {} {P {set k 1; puts $k}}
q
### escsp
if {1} {puts a\ }
puts b
### substk
proc f {n} {if {$n == 0} {return [subst {$k}]}; set k 1; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
### helperbreak
proc h {} {return -code break}
proc f {n} {if {$n == 1} {h}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
### lsortcmd
proc cmp {a b} {upvar 1 k k; return [info exists k]}
proc f {n} {if {$n == 0} {return [lsort -command cmp {b a}]}; set k 1; return [f [expr {$n-1}]]}
puts [catch {f 3} m]$m
