# tcl-dialect: tcl8.6
package require clay
proc mk {name} {
    clay::define $name {
        method m {} {return 1}
    }
    return $name
}
mk Foo
