### fe1
proc p {} {
    set l 5
    foreach q $l {puts <$q>}
}
p
### fe2
proc p {} {
    set l abc
    foreach q $l {puts <$q>}
    puts done
}
p
### fe3
set l abc
foreach q $l {puts <$q>}
### fe4
proc p {} {
    set l {a b}; set m 3
    foreach q $l r $m {puts <$q$r>}
}
p
### fe5
proc p {} {
    set l abc
    foreach q [list $l] {puts <$q>}
    foreach q "$l" {puts <$q>}
}
p
### fe6
proc p {} {
    set l abc; set v q
    foreach $v {1 2} {puts <$q>}
}
p
