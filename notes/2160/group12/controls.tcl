proc t1 {} {
    set out {}
    foreach {k v} {a 1 b 2 c 3} {
        switch -- $k {
            a { lappend out A }
            b { foreach {x y} {p q r s} { lappend out $k$x$y; if {$x eq "r"} { continue } ; lappend out after } }
            c { foreach x {1 2 3} { if {$x == 2} break; lappend out c$x } }
        }
        lappend out end$k
    }
    return $out
}
proc t2 {} {
    set out {}
    foreach a {1 2 3} {
        if {$a == 2} { foreach b {x y z} { if {$b eq "y"} continue; lappend out $a$b } } else { lappend out n$a }
        if {$a == 3} { foreach b {u v} { lappend out $a$b; if {$b eq "u"} { break } } }
    }
    return $out
}
proc t3 {} {
    set out {}
    foreach a {1 2} {
        foreach b {x y} {
            switch $b { x { foreach c {p q} { if {$c eq "q"} { continue }; lappend out $a$b$c } } y { lappend out $a$b } }
        }
        while {[llength $out] < 3} { lappend out w }
        for {set i 0} {$i < 2} {incr i} { foreach z {m n} { if {$z eq "n"} break; lappend out $a$i$z } }
    }
    return $out
}
proc t4 {} {
    set out {}
    foreach a {1 2 3} {
        if {$a == 1} continue
        set r [lmap b {x y} { if {$b eq "y"} { continue }; set b }]
        foreach {k v} {k1 v1 k2 v2} { if {$k eq "k2"} { foreach q {1 2} { lappend out $a$k$q } } else { lappend out $a$k$r } }
        if {$a == 3} break
    }
    return $out
}
proc t5 {} {
    set out {}
    foreach a {1 2} {
        catch { foreach b {x y} { if {$b eq "y"} { error boom }; lappend out $a$b } } m
        lappend out $m
        if {[info commands dict] ne ""} {
        dict for {k v} {d1 1 d2 2} { foreach w {i j} { if {$w eq "j"} continue; lappend out $k$w } }
        }
    }
    return $out
}
foreach t {t1 t2 t3 t4 t5} { puts "$t: [$t]" }
