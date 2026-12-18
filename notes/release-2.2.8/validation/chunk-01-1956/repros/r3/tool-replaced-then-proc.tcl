# tcl-dialect: tcl8.6
package require tool
proc ::tool::define {n b} {return replaced}
proc mk {} {
    tool::define Ghost {
        method m {} {return 1}
    }
}
mk
puts [info object isa class Ghost]
