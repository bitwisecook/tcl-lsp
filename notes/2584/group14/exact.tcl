foreach n {A B C} {
    oo::class create $n {
        method StartBrowser {exe address tmpfile} {
            return 0
        }
    }
}
