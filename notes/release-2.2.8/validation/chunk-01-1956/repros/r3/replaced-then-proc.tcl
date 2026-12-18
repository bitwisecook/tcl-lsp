# tcl-dialect: tcl8.6
package require clay
proc ::clay::define {n b} {return replaced}
proc mk {} {
    clay::define Ghost {
        method m {} {return 1}
    }
}
mk
puts [info object isa class Ghost]
