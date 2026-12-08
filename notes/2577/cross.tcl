proc a {} {
    set i [gets stdin]
    eval $i
}
proc b {} {
    for {set i 10} {$i > 0} {incr i -1} {
        puts $i
    }
}
for {set i 0} {$i < 10} {incr i} {
    puts $i
}
set i [gets stdin]
