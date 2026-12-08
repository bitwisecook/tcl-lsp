proc p {d} {
    dict with d {puts "$a $b"}
}
p {a x b y}
