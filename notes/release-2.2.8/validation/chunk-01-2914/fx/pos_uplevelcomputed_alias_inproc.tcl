set s {set zz 1}
uplevel #0 $s
proc Impl {args} {return obj}
interp alias {} Make {} Impl
proc run {} {
    set q [Make new]
    puts $absent
}
run
