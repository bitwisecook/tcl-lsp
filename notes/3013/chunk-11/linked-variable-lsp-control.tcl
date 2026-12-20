namespace eval sample {variable count 41}
proc increment_link {} {
    upvar #0 ::sample::count linked
    incr linked
}
puts [increment_link]
