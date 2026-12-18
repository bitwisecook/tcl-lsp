catch {
    oo::class create Foo {
        method m {x} {return [my n $x]}
        method n {x} {return $x}
    }
}
