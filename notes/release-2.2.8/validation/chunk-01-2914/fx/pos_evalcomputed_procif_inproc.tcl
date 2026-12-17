set s {set zz 1}
eval $s
if {1} {proc Make {args} {return obj}}
proc run {} {
    set q [Make new]
    puts $absent
}
run
