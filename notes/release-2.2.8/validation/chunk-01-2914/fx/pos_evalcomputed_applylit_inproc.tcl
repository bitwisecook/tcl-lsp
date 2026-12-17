set s {set zz 1}
eval $s
apply {{} {proc Make {args} {return obj}}}
proc run {} {
    set q [Make new]
    puts $absent
}
run
