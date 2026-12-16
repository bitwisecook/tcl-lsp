set a 1
switch -glob -- $argv x { } default {
    set a 2
    if {$a == 1} {puts one} else {puts two}
}
