set v go
after 0 {set ::go 1}
vwait $v
load $v
unload $v
regexp $v x
