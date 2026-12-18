# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {my variable v; set v 1; return $v}
}
