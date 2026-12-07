proc tail_results {opts} {
    lmap opt $opts {
        regexp $opt -- A a
    }
}
set statuses [tail_results {-nocase -nocase}]
puts [list [llength $statuses] $statuses]
