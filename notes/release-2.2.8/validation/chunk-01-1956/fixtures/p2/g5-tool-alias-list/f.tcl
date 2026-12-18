# tcl-dialect: tcl8.6
package require tool
set d [list ::tool::define]
{*}$d Foo {
    method m {} {return 1}
}
