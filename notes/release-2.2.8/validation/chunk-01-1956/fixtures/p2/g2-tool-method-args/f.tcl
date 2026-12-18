# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    method m {a {b 2} args} {return $a$b$args}
}
set o [Foo new]
$o m
