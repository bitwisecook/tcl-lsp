### o121 break
proc f {n} {if {$n == 0} {return -code break}; if {$n > 50} {puts [f 1]}; return [f [expr {$n-1}]]}
puts [catch {foreach i {1 2} {f 2; puts $i}} m]$m
### o121 return
proc f {n} {if {$n == 0} {return -code return x}; if {$n > 50} {puts [f 1]}; return [f [expr {$n-1}]]}
proc g {} {f 2; return after}
puts [g]
### o121 helper level
proc h {} {info level}
proc f {n} {if {$n == 0} {return [h]}; if {$n > 50} {puts [f 1]}; return [f [expr {$n-1}]]}
puts [f 3]
### o121 uplevel -caller
proc f {n} {if {$n == 0} {return [uplevel 0 {info level}]}; if {$n > 50} {puts [f 1]}; return [f [expr {$n-1}]]}
puts [f 3]
### o121 ns
namespace eval N {proc f {n} {if {$n == 0} {return [namespace current]}; if {$n > 50} {puts [f 1]}; return [f [expr {$n-1}]]}}
puts [N::f 3]
### o121 in uplevel
proc f {n} {if {$n == 0} {return a}; if {$n > 50} {puts [f 1]}; foreach x {1 2} {return [f [expr {$n-1}]]}}
puts [f 3]
### o121 unset trace
proc tr {args} {puts unset}
proc f {n} {if {$n == 0} {puts zero; return a}; if {$n > 50} {puts [f 1]}; set k 1; trace add variable k unset tr; return [f [expr {$n-1}]]}
puts [f 3]
### o121 link to local
proc f {n v} {upvar 1 $v x; if {$n == 0} {return $x}; if {$n > 50} {puts [f 1 x]}; set y $n; return [f [expr {$n-1}] y]}
set z 9; puts [f 2 z]
### up1
proc P {body} {uplevel 1 $body}
proc q {} {set i 0; foreach i {1 2} {P {set x [break]}; puts $i}}
puts [catch {q} m]$m
### up2
proc P {body} {uplevel 1 $body}
proc q {} {P {set x [return 5]}; return 6}
puts [catch {q} m]$m
### up3
proc P {body} {uplevel 1 $body}
proc q {} {set c return; P {$c 5}; return 6}
puts [catch {q} m]$m
### up4
proc P {body} {uplevel 1 $body}
proc q {} {set c break; foreach i {1 2} {P {$c}; puts $i}; return 6}
puts [catch {q} m]$m
### up5
proc P {body} {uplevel 1 $body}
proc q {} {P {puts [info level]; set y 3}; return $y}
puts [catch {q} m]$m
### up6
proc P {body} {uplevel 1 $body}
proc q {} {P {if {[catch {set y 3}]} {puts a}}; P {set y}}
puts [catch {q} m]$m
### up7
proc P {body} {uplevel 1 $body}
proc q {} {set y 4; P {set y 3; puts a}; return $y}
puts [catch {q} m]$m
### up8
proc P {body} {uplevel 1 $body}
proc q {} {set y 4; P {set k $y; if {0} {puts z}}}
puts [catch {q} m]$m
### up9
proc P {body} {uplevel 1 $body}
proc q {} {set y 4; set r [P {set k $y; if {0} {puts z}}]; return <$r>}
puts [catch {q} m]$m
### up10
proc h {} {return -code break}
proc P {body} {uplevel 1 $body}
proc q {} {foreach i {1 2} {P {h}; puts $i}}
puts [catch {q} m]$m
### m1
set a 1
proc p {b} { global a; if {0 + $b} {puts $b}; set b $a; return ok}
puts [p 1]$a
### m2
proc p {b} { if {0 + $b} {puts $b}; set a 1; append a 2; set b $a; return ok}
puts [p 1]
### m3
proc p {b} { if {0 + $b} {puts $b}; set a {1 2}; set k [lindex $a 0]; set b $k; return ok}
puts [p 1]
### m4
proc p {b} { if {0 + $b} {puts $b}; set a 1; set b [incr a]; return ok}
puts [p 1]
### m5
proc p {b} { if {0 + $b} {puts $b}; set a(x) 1; set b $a(x); return ok}
puts [p 1]
### m6
proc p {b} { if {0 + $b} {puts $b}; foreach {u v} {1 2} {}; set b $u; return ok}
puts [p 1]
### m7
proc p {b} { if {0 + $b} {puts $b}; set aa 1; set b "x${aa}y"; return ok}
puts [p 1]
### m8
proc p {b} { if {0 + $b} {puts $b}; set aa 1; set b [set aa]; return ok}
puts [p 1]
### m9
proc p {b} { if {0 + $b} {puts $b}; set aa 1; set v aa; set b [set $v]; return ok}
puts [p 1]
### m10
proc p {b} { if {0 + $b} {puts $b}; lappend aa 1; set b [llength $aa]; return ok}
puts [p 1]
### m11
proc p {b} { set a 1; if {0 + $b} {puts $b; set c $a; set b $c}; return ok}
puts [p 1]
### m12
set b 1
if {0 + $b} {puts $b}
set a 1
set b $a
puts ok
### m13
oo::class create C {method m {b} { if {0 + $b} {puts $b}; set a 1; set b $a; return ok}}
puts [[C new] m 1]
### m14
proc p {b} { if {0 + $b} {puts $b}; set a [list 1]; if {$b} {set b $a} else {set b [lindex $a 0]}; return ok}
puts [p 1]
### m15
proc p {b} { if {0 + $b} {puts $b}; set a 5; set b [expr {$a > 3 ? $a : 0}]; return ok}
puts [p 1]
### m16
proc p {b} { if {0 + $b} {puts $b}; set a.b 5; set b ${a.b}; return ok}
puts [p 1]
### m17
namespace eval N {proc p {b} { if {0 + $b} {puts $b}; set a 5; set b $a; return ok}}
puts [N::p 1]
### m18
proc p {b} { set l {1 2}; proc q {} {return 3}; if {0 + $b} {puts $b}; set a [llength $l]; set b $a; return ok}
puts [p 1]
### m19
proc p {} { set a 3; if {2} {incr a 2} else {return no}; incr a; return ok }
puts [p]
### m20
proc p {} { set a 3; switch x {x {append a 2; lappend a 5}}; return ok }
puts [p]
### m21
proc p {} { set a 3; for {incr a} {0} {} {}; return ok }
puts [p]
### m22
proc p {} { set a 3; if {1} {set b [incr a]}; return ok }
puts [p]
### m23
proc p {} { array set a {x 1}; if {1} {incr a(x)}; return ok }
puts [p]
### m24
proc p {} { set a(x) 1; if {1} {incr a(x)}; return ok }
puts [p]
### m25
proc p {} { set d {}; if {1} {unset d}; return ok }
puts [p]
### m26
proc p {} { set d 1; set k 2; if {1} {lassign {1 2} d k; unset d k}; return ok }
puts [p]
