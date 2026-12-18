proc p {} {
    puts [set a([expr {$k+1}]) 1]
}
p
