proc run {script} {
    foreach i {1 2} {
        catch $script
    }
    puts $total
}
run {incr total}
