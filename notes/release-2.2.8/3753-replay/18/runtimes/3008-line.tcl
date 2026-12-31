proc preceded {} {
    foreach outer {1} \
        {
        error example
        foreach inner {1} {}
    }
}
catch preceded
puts $::errorInfo
