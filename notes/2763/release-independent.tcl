set statuses [lmap opt {-nocase -nocase} {
    regexp $opt -- A a
}]
puts [list [llength $statuses] $statuses]
