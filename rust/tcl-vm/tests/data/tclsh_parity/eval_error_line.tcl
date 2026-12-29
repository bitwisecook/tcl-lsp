# The line of an error inside `eval`, where `eval` is not on the first line of
# the script around it.
proc lines {script} {
    catch $script message
    regexp -all -inline {\([^)]*line [0-9]+\)} $::errorInfo
}
puts [lines {eval {
    set a 1
    error x
}}]
puts [lines {
    set b 1

    eval {
        set a 1
        error x
    }
}]
puts [lines {
    eval {
        eval {
            set a 1

            error x
        }
    }
}]
proc p {} {
    set b 1
    eval {
        set a 1
        error x
    }
}
puts [lines p]
set body {
    set a 1
    error x
}
puts [lines {
    set b 1
    eval $::body
}]
