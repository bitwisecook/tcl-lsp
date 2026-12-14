proc multiline {} {
    foreach outer {
        1
    } {
        error example
        foreach inner {1} {}
    }
}
catch multiline
puts [string map [list \n { | }] $::errorInfo]
