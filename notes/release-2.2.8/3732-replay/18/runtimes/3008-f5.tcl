proc body {} {
    set x \
        [info frame 0]
    puts $x
    list a \
      b [puts [info frame 0]]
}
body
interp alias {} ev {} eval
ev {puts [info frame 0]}
