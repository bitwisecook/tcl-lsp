set s {set zz 1}
uplevel #0 $s
proc Make {args} {return obj}
proc run {} {
    set q [Make new]
    puts $absent
}
run
