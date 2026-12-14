proc t4 {} {
    foreach outer {1} {
        error example
        foreach inner {1} {}
    }
}
catch t4
puts $::errorInfo
