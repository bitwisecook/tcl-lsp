package require tcltest
proc outer {} {
    proc Make {args} {return obj}
    Make new
    puts $absent
}
outer
