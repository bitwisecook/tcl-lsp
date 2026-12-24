# #2763: Preserve a generic tail command’s result in compiled lmap bodies
lmap opt {-n -no -noc -noca -nocas -nocase} {
    regexp $opt -- A a
}
