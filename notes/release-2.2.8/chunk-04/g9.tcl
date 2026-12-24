### indent-str
proc p {} {
    if {1} {
        puts "a
        b"
        set x {
            k v
        }
        puts $x
        if {[llength $x] == 2} {
            puts "c
            d"
        }
    }
}
p
### indent-ok
proc p {x} {
    if {1} {
        puts a
        if {$x} {
            puts b
            foreach i {1 2} {
                puts $i
            }
        }
        puts [list a \
            b]
    }
}
p 1
### indent-for
proc p {} {
    for {
        set i "a
        b"
    } {0} {} {puts x}
    puts $i
}
p
### indent-comment
proc p {} {
    if {1} {
        # one
        puts a
        # two
    }
    puts b
}
p
