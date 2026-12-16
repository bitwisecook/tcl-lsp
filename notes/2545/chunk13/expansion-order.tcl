proc run {} {
    set a [format %c 123]
    set r [list {*}$a {*}$b]
}
catch run result
puts $result
