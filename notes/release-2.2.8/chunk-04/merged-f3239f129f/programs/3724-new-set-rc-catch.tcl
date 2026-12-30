proc run {script} {
    foreach i {1 2} {
        set rc [catch $script msg]
    }
    puts $total
}
run {incr total}
