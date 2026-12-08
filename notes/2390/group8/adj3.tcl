proc p {a} {regexp $a x; return foo}
puts [p "("]
