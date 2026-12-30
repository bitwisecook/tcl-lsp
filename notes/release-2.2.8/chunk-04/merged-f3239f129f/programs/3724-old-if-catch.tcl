proc run {script} {
    foreach i {1 2} {
        if {[catch $script err]} {puts "failed: $err"}
    }
    puts $total
}
run {incr total}
