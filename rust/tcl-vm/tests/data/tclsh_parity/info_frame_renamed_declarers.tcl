switch [llength [info commands ::oo::class]] {
    0 {puts legacy}
    default {
        proc describe {frame} {
            set result {}
            foreach key {class object method} {
                switch [dict exists $frame $key] {1 {lappend result $key [dict get $frame $key]}}
            }
            set result
        }
        oo::class create C {method m {} {rename ::C ::D; info frame 0}}
        puts [describe [[C new] m]]
        oo::object create o
        oo::objdefine o method m {} {rename ::o ::o2; info frame 0}
        puts [describe [o m]]
        oo::class create E {method m {} {rename [self] ::ren; info frame 0}}
        puts [describe [[E new] m]]
        oo::class create H {
            constructor {} {rename ::H ::H2; puts [describe [info frame 0]]}
            destructor {rename ::H2 ::H3; puts [describe [info frame 0]]}
        }
        [H new] destroy
        oo::class create I {method m {} {interp hide {} I J; set a [describe [info frame 0]]; interp expose {} J K; list $a [describe [info frame 0]]}}
        puts [[I new] m]
        oo::class create P {method m {} {q; describe [info frame 0]}}
        proc q {} {rename ::P ::Q; puts [describe [info frame -1]]}
        puts [[P new] m]
    }
}
