proc f {} {
    set p "again"   
    set p "final"
    return $p
}
puts [f]
