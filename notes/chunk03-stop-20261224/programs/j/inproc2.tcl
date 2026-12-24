proc d {} {
 set t 0
 set u 5
 set c 10; foreach t $c {puts x}
 puts "$t $u"
 incr u
 puts [info locals]$u
}
puts [catch d m]
