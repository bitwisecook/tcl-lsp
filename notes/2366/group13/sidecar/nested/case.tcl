proc p {} {
    set g 5
    db_query {select 1}
    if {$g == 5} {puts five} else {puts other}
}
p
