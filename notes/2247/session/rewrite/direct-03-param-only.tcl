proc p {d} {
    ::tcl::dict::with d {puts "$a $b"}
}
p {a x b y}
