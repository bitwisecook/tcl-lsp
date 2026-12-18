# tcl-dialect: tcl8.6
package require clay
set ::g 1
clay::define Foo {
    method m {} {global g; return $g}
}
