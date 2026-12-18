# tcl-dialect: tcl8.6
package require clay
set cls Foo
clay::define $cls {
    method m {x} {return [my n $x]}
    method n {x} {return $x}
}
set o [Foo new]
$o m 1
