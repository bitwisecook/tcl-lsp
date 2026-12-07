#!/usr/bin/env jimsh
proc loop {} {
    foreach {"a b} {1 2} {}
}
loop
puts [list [info exists {a b}] [info exists a] [info exists b]]
