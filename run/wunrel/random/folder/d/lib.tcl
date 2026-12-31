
oo::class create Alpha {
 variable cnt tab arr
 constructor args {set cnt 3}
 method Hid {} {puts h}
 method Zed {} {puts z}
 export Zed
 method ping {} {{*}[list my Hid]}
 method pong {{x 1}} {puts [expr {[string length [self method]] > 0}]}
 method sum args {set [my varname cnt] 9; puts $cnt}
 method tap args {puts tap; next {*}$args}
 filter tap
}
