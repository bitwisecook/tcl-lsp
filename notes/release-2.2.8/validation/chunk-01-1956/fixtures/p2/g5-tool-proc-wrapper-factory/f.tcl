# tcl-dialect: tcl8.6
package require tool
proc mk {name} {
    tool::define $name {
        method m {} {return 1}
    }
    return $name
}
mk Foo
