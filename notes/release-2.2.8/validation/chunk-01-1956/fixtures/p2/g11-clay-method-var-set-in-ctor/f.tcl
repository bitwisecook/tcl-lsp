# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    constructor {} {my variable v; set v 1}
    method m {} {my variable v; return $v}
}
