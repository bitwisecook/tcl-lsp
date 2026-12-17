catch {package require NoSuchPkgXyz}
proc Make {args} {return obj}
proc run {} {
    set q [Make new]
    puts $absent
}
run
