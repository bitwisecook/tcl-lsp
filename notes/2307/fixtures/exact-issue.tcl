proc p {} {
    set go 0
    for {} {$go} {} { puts x }
    incr go
}
puts [p]
