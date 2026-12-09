proc p {a} {puts [string length $a]}
after 0 {p "ab"}
update
