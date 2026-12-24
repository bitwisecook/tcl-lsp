proc p {x} {
    set r [catch {return $x} e]
    puts "$r $e"
}
p 5
