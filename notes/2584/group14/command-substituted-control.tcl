proc mk {n} {
    oo::class create [string toupper $n] {
        method start {} {}
    }
}
mk a
