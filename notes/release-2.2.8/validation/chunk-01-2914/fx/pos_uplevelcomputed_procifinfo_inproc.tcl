set s {set zz 1}
uplevel #0 $s
if {[info commands Make] eq ""} {proc Make {args} {return obj}}
proc run {} {
    set q [Make new]
    puts $absent
}
run
