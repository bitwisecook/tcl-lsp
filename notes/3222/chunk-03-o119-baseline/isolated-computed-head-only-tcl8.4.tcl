proc p {} {
    foreach {n d cmd} {9223372036854775807 1 incr} {break}
    $cmd n 1
    return $n
}
puts "value=[p]"


# -------------
# optimised: 3 rewrite(s)
# O119  Remove packed set (moved to foreach)
# O119  Remove packed set (moved to foreach)
# O119  Pack set statements into foreach
