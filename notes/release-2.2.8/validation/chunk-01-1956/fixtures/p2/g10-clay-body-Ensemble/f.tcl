# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    Ensemble e::sub {a} {return $a}
}
