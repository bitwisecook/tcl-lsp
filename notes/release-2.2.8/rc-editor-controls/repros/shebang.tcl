#!/usr/bin/env jimsh
class system {model ""}
proc {system model} {} {{seen 0}} {
    incr seen
    return $seen
}
set instance [system new]
puts [$instance model]
puts [$instance model]
