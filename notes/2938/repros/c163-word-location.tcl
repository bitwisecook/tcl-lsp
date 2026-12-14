proc preceded {} {
    foreach outer {1} \
        {
        error example
        foreach inner {1} {}
    }
}
proc quoted {} {
    foreach outer {1} "
        error example
        foreach inner {1} {}
    "
}
foreach command {preceded quoted} {
    catch $command
    puts [string map [list \n { | }] $::errorInfo]
}
