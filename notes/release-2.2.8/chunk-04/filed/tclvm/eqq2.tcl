set t {"a"}; puts [catch {expr $t=="a"} e]:$e; set t {"ab"}; puts [catch {if $t=="ab" {puts y}} e]:$e
