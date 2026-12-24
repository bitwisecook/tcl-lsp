switch [catch {info frame}] {
    1 {puts legacy}
    default {
        proc owner {frame} {
            switch [dict exists $frame proc] {
                0 {return none}
            }
            dict get $frame proc
        }
        proc report {label script} {puts [list $label [uplevel 1 $script]]}
        namespace eval away {}

        proc p {} {rename p q; info frame 0}
        report renamed {owner [p]}
        proc p {} {rename p ::away::q; info frame 0}
        report moved {owner [p]}
        proc p {} {rename p {}; info frame 0}
        report deleted {owner [p]}
        proc p {} {proc p {} {}; info frame 0}
        report redefined {owner [p]}

        proc callee {} {info frame -1}
        proc caller {} {rename caller called; callee}
        report calling {owner [caller]}
        proc p {} {rename p body; eval {info frame 0}}
        report evaluated {owner [p]}

        proc p {} {
            interp hide {} p concealed
            set hidden [owner [info frame 0]]
            interp expose {} concealed shown
            list $hidden [owner [info frame 0]]
        }
        report hidden {p}

        namespace eval source {
            namespace export w
            proc w {} {rename ::source::w ::source::x; info frame 0}
        }
        namespace import source::w
        report imported {owner [w]}
        namespace eval gone {proc p {} {namespace delete ::gone; info frame 0}}
        report dying {owner [gone::p]}

        proc watch {old new op} {set ::seen [owner [info frame 0]]}
        proc p {} {rename p traced; info frame 0}
        trace add command p rename watch
        report trace {list [owner [p]] $seen}
    }
}
