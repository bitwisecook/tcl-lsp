package require clay
catch {
    clay::define Foo {
        method m {x} {return $x}
    }
}
