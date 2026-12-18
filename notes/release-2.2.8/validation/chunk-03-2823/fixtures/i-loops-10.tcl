proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x CLEANCMD
    upvar 0 x y
    foreach i0 {1 2} {
        foreach i1 {1 2} {
            foreach i2 {1 2} {
                foreach i3 {1 2} {
                    foreach i4 {1 2} {
                        foreach i5 {1 2} {
                            foreach i6 {1 2} {
                                foreach i7 {1 2} {
                                    foreach i8 {1 2} {
                                        foreach i9 {1 2} {
                                            set y [gets stdin]
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    eval $x
}
p
