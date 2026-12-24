### a3356
set h [open one.txt w]; puts $h hello; close $h
proc g {} {foreachLine line one.txt {puts $line}}
g
### b3356
set h [open one.txt w]; puts $h hello; close $h
proc g {} {set line x; foreachLine line one.txt {append line 1; puts $line}; puts $line}
g
### c3356
set h [open one.txt w]; puts $h hello; close $h
proc g {} {set line x; foreachLine line one.txt {}; puts $line}
g
### d3356
set h [open one.txt w]; puts -nonewline $h ""; close $h
proc g {} {set line x; foreachLine line one.txt {}; puts $line}
g
### e3356
set h [open one.txt w]; puts $h "a\nb"; close $h
proc g {} {set n 0; foreachLine line one.txt {incr n; if {$line eq "a"} continue; break}; puts $n$line}
g
### f3356
puts [readFile [info script]]; writeFile z.txt hi; puts [readFile z.txt]
