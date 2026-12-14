proc simple {} {
    foreach outer {1} {
        error example
    }
}
proc nested {} {
    foreach outer {1} {
        error example
        foreach inner {1} {}
    }
}
proc continued {} {
    set r {}
    foreach outer {1 2} {
        if {$outer == 1} continue
        error example
        foreach inner {1} {}
    }
}
foreach command {simple nested continued} {
    catch $command
    puts [string map [list \n { | }] $::errorInfo]
}
