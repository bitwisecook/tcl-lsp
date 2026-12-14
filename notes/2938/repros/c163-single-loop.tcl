proc t4 {} {
    foreach outer {1} {
        error example
    }
}
catch t4
puts $::errorInfo
