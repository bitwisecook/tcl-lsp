foreach args {{{a b c} 5 6 x} {{a b c} 3 3 x} {{a b c} 2 2 x} {{a b c} 3 5} {{a b c} 4 4} {{} 0 0 x} {{} 1 1 x} {{} 0 0} {{a b c} end+1 end+1 x} {{a b c} -1 -1 x} {{a b c} 5 4 x} {{a b c} 2 1 x} {{a b c} 3 2 x} {{a b c} end end x}} {
    set ::errorCode NONE
    set rc [catch {eval lreplace $args} r]
    puts [list $args $rc $r $::errorCode]
}
