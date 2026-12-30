# What `file` does to files, and what it reports of them (#3542).
proc t {args} {
    set c [catch {uplevel 1 $args} m]
    regsub {^file[0-9]+$} $m channel m
    puts [string map [list [pwd] PWD] "$args -> $c {$m} [expr {$c ? $::errorCode : ""}]"]
}
set home [pwd]
set scratch /tmp/file-parity-[expr {int(rand()*1e9)}]-[clock clicks]
file mkdir $scratch/w
cd $scratch/w
close [open a w]
file mkdir d d/sub
file attributes a -permissions 0644
file attributes d -permissions 0755
file attributes d/sub -permissions 0755
foreach m {atime attributes channels copy link lstat owned readlink rename stat tempfile type mtime} { t file $m }
t file copy a b
t file copy a b
t file copy -force a b
t file copy -f a b
t file copy nope b2
t file copy a b c
t file copy a b d
t file copy d a
t file copy -force d a
t file copy -force a d/sub/x
t file copy -force d/sub b
t file copy -force d/a a/z
t file copy d d2
t file copy d d2
t file copy -force d d2
t file copy /nope/x /nope/y
t file copy a /nope/y
t file copy a {}
t file copy {} a
t file rename a a9
t file rename a9 b
t file rename -force a9 b
t file rename nope b2
t file rename b d2
t file rename d2/b d2/c d2/e
t file rename d d/sub/q
t file rename -- d2 d3
t set found [lsort [glob -nocomplain * */* */*/*]]
t file link l b
t file link l b
t file link l2 nope
t file link nod/l b
t file link -hard h b
t file link -symbolic s d
t file link -s s2 d
t file link -x s d
t file link l
t file link b
t file link nope
t file link -hard h2 d
t file readlink l
t file readlink b
t file readlink nope
t file type l
t file type b
t file type d
t file type nope
t file type {}
t file mtime b 1000000000
t file mtime b
t file atime b 1100000000
t file atime b
t file atime b x
t file mtime nope x
t file mtime nope 1
t file mtime b 0x10
t file mtime d 1000000000
t file mtime s
t file owned b
t file owned nope
t file system nope
t file system {}
t file volumes x
t file attributes nope
t file attributes b -perm
t file attributes b -permissions 0600
t file attributes b -permissions
t file attributes b -permissions u+x,go=r
t file attributes b -permissions
t file attributes b -permissions rwxr-x--x
t file attributes b -permissions
t file attributes b -permissions +t
t file attributes b -permissions
t file attributes b -permissions zz
t file attributes b -permissions 493
t file attributes b -permissions
t file attributes b -permissions rwsr-Sr-T
t file attributes b -permissions
t file attributes b -permissions a-w,u+s
t file attributes b -permissions
t file attributes b -owner nosuchuser
t file attributes b -group nosuchgroup
t file attributes b -x
t file attributes b -hidden
t file attributes nope -owner
t file attributes nope -permissions 0600
t file attributes b -permissions 0644 -permissions
t file attributes b -permissions 0644
t file stat nope st
t file stat b st
t info exists st(ctime)
foreach k {type mode nlink size atime} {puts "$k $st($k)"}
t file lstat l ls
puts $ls(type)
set sc 1
t file stat b sc
t file readable b
t file readable nope
t file executable b
t file executable d
t file delete l l2 h s b
t file delete d
t file delete -force d d2 d3 a
t file copy ~nouserx a
t file type ~nouserx
close [open p w]
foreach m {0 1 7 077 0777 { 0644} 0o644 089 {} -1} {
    puts "$m: [catch {file attributes p -permissions $m} r] $r [file attributes p -permissions]"
}
if {![catch {file tempfile} f]} {
    close $f
    set f [file tempfile x [pwd]/abc.def]
    puts [string match [pwd]/abc*.def $x],[file attributes $x -permissions],[file exists $x]
    puts $f hi
    seek $f 0
    puts [gets $f]
    close $f
    t file tempfile x nope/abc.def
    t file tempfile a(b)(c) [pwd]/z
    set y 1
    t file tempfile y(c) [pwd]/z
}
if {![catch {file tempdir} d]} {
    t file tempdir a b
    puts [file isdirectory $d],[file attributes $d -permissions]
    file delete $d
    set d [file tempdir [pwd]/abc.def]
    puts [string match [pwd]/abc.def* $d],[file isdirectory $d]
    t file tempdir nope/abc.def
}
cd $home
file delete -force $scratch
