set opts {-nocase -nocase}
set code {lmap opt $opts {
    regexp $opt -- A a
}}
set statuses [eval $code]
puts [list [llength $statuses] $statuses]
