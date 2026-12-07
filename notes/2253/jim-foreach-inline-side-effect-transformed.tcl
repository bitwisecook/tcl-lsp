#!/usr/bin/env jimsh
proc loop {} {
    foreach {"a b} {1 2} {}
}
foreach {"a b} {1 2} {}
puts [list [info exists {a b}] [info exists a] [info exists b]]
