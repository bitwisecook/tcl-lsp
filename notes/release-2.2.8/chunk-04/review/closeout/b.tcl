### keep1
proc f {} {set b 5; puts $b; puts "x$b"; return $b}
puts [f]
### keepincr
proc f {} {incr n 5; puts $n}
f
### keepappend
proc f {} {append s ab; puts $s}
f
### keeplappend
proc f {} {lappend s ab; puts $s}
f
### keeploop
proc f {} {set b 5; foreach i {1 2} {puts $b}; if {$b > 3} {puts big}}
f
### keeploop2
proc f {} {foreach i {1 2} {set b 5; puts $b}}
f
### keepexists
proc f {} {if {![info exists b]} {set b 5}; puts $b}
f
### keepexists2
proc f {} {puts [info exists b]; set b 5; puts $b}
f
### keepcatch
proc f {} {catch {set b 5}; puts $b}
f
### keepcatch2
proc f {} {catch {puts $b}; set b 5; puts $b}
f
### keepfor
proc f {} {for {set i 0} {$i < 3} {incr i} {set k 7; puts $k$i}; puts $k}
f
### keeptop
set b 5
puts $b
if {$b > 2} {puts big}
### keepbranch
proc f {p} {if {$p} {set b 5} else {set b 5}; puts $b}
f 1
### keepswitch
proc f {p} {switch $p {a {set b 5} default {set b 5}}; puts $b}
f a
### keepdead
proc f {} {if 0 {puts $b}; set b 5; puts $b}
f
### keepunset
proc f {} {unset -nocomplain b; set b 5; puts $b}
f
### keepunset2
proc f {} {set b 5; puts $b; unset b}
f
### keepcmdsub
proc f {} {set b [string length abc]; puts $b; if {$b == 3} {puts three}}
f
### keepparam
proc f {{b 5}} {puts $b}
f
### keepfirsthalf
proc f {} {set b 5; set c $b; puts $c; puts $b; append b x; puts $b}
f
### keepwhile
proc f {} {set b 5; while 1 {puts $b; break}; puts $b}
f
### keeptry
proc f {} {try {set b 5} finally {puts z}; puts $b}
f
### keepother
proc f {p} {if {$p} {puts [catch {puts $u}]}; set b 5; puts $b}
f 1
