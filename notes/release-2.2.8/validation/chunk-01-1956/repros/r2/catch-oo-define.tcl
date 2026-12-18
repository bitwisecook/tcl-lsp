oo::class create Foo {}
catch {
    oo::define Foo {
        method m {x} {return $x}
    }
}
