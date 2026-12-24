### meth-simple
oo::class create C {method lv {} {return [info level]}}
C create c
proc f {n} {if {$n == 0} {return [c lv]}; return [f [expr {$n-1}]]}
puts [f 3]
### meth-upvar
oo::class create C {method lv {} {upvar 1 k k; return [info exists k]}}
C create c
proc f {n} {if {$n == 0} {return [c lv]}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### meth-uplevel
oo::class create C {method lv {} {return [uplevel 1 {info exists k}]}}
C create c
proc f {n} {if {$n == 0} {return [c lv]}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### meth-up2
oo::class create C {method lv {} {return [uplevel 2 {info exists k}]}}
C create c
proc f {n} {if {$n == 0} {return [c lv]}; set k 1; return [f [expr {$n-1}]]}
puts [f 3]
### ens-info
proc f {n} {if {$n == 0} {return [::tcl::info::level]}; return [f [expr {$n-1}]]}
puts [f 3]
### ens-info-t
proc f {n} {if {$n == 0} {return [tcl::info::level]}; return [f [expr {$n-1}]]}
puts [f 3]
### helper-tail
proc h {} {return [info level]}
proc f {n} {if {$n == 0} {return [h]}; return [f [expr {$n-1}]]}
puts [f 3]
### o121-meth
oo::class create C {method lv {} {return [info level]}}
C create c
proc g {} {return [c lv]}
proc f {} {return [g]}
puts [f]
### join-bad
proc p {} {set l "\}"; puts "{$l"}
p
### join-bad2
proc p {} {puts "{"}
p
### join-bad3
proc p {} {set l x; puts "{$l"}
p
### join-top
puts a
proc p {} {set l "\}"; puts "{$l"; puts "{}$l"}
puts b
