proc run {t} {
    foreach i {1 2} {
        append out [subst $t]
    }
    puts $total
}
run {[incr total]}
