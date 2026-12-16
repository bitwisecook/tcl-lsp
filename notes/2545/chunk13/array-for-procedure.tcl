proc run {} {
    array set a {x 1}
    array for {k v} a { lappend out $v }
    return $out
}
run
