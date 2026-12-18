# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    method m {} {return 1}
}
set o [Foo new]
$o cget
$o destroy
$o nosuch
