proc p {} {
    upvar 0 target alias
    puts [list [catch {error before; set alias 7}] $target]
}
p
