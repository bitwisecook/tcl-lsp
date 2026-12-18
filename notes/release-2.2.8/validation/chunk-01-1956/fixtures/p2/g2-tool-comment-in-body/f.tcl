# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    # a comment
    method m {} {return 1}
    # another
}
set o [Foo new]
$o m
