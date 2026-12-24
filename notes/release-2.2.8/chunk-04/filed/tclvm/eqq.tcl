set t {"a b"}; puts [catch {expr $t=="a"} e]:$e; puts [catch {expr "$t==\"a\""} e]:$e; puts [catch {expr {"a b"=="a"}} e]:$e; if $t=="a" {puts y} else {puts n}
