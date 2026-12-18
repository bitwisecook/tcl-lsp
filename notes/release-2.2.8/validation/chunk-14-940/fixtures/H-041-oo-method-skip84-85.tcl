oo::class create C {
    method m {} {
        set ys {}
        foreach i {1 2 3} {
            if {$i % 2} {lappend ys $i}
        }
        return $ys
    }
}
puts [[C new] m]
