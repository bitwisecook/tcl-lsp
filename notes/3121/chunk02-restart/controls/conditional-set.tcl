proc p {branch} {
    if {$branch} {set m 1}
    puts [list $m [set n 1]]
}
p 0
