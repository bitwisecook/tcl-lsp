# tcl-dialect: tcl8.6
package require clay
set d [list ::clay::define]
{*}$d Foo {
    method m {} {return 1}
}
