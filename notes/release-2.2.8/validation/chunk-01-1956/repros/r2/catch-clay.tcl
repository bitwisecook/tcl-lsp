package require clay
catch {
    clay::define Foo {
        method m {x} {return [my n $x]}
        method n {x} {return $x}
    }
}
