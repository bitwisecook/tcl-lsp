proc p {} {
    upvar 0 target alias
    puts "[set alias 7] $target"
}
p
