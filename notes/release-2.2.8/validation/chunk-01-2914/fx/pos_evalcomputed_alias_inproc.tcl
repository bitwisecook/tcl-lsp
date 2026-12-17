set s {set zz 1}
eval $s
proc Impl {args} {return obj}
interp alias {} Make {} Impl
proc run {} {
    set q [Make new]
    puts $absent
}
run
