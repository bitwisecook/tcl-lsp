# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {return [later]}
}
proc later {} {return 2}
