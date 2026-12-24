# The line of each command in turn, after continued lines, multi-line words,
# several commands on one line, and code read earlier in the file (#2951).
proc fails {script} {
    catch $script message
    regexp -all -inline {line [0-9]+} $::errorInfo
}
proc last {} {
    set a 1; set b 2
    set c {one
two
three}
    set d [list 1 \
        2 \
        3]; error at-last
}
puts [fails last]
puts [fails {
    set x 1

    set y "a
b"
    last
}]
for {set i 0} {$i < 3} {incr i} {
    puts [fails {
        uplevel #0 {
            set z 1; set w 1

            set v 1; error in-eval
        }
    }]
}
proc again {} {
    foreach v {1 2} {
        set u $v

        if {$v == 2} { error second }
    }
}
puts [fails again]
puts [fails last]
