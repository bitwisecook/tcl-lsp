# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    Ensemble e::sub {a} {return $a}
    method m {} {return [my e sub 1]}
}
set o [Foo new]
$o m
