proc p {line} {
    puts [list [eval {if {[regexp {(a)} $line -> start]} {}; puts $start}] [set dummy 1]]
}
p b
