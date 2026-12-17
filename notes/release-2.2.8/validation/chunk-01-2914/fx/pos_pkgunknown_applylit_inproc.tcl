catch {package require NoSuchPkgXyz}
apply {{} {proc Make {args} {return obj}}}
proc run {} {
    set q [Make new]
    puts $absent
}
run
