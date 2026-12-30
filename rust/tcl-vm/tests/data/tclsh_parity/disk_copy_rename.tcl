# `file copy`, `file rename` and `file mkdir`: what they do, and each refusal.
# `@name` in a case is a path in a scratch directory of the script's own,
# and shows as `@name` in what it prints.
set scratch /tmp/disk-parity-[expr {int(rand()*1e9)}]-[clock clicks]
file mkdir $scratch
proc row {label script} {
    global scratch
    set status [catch {uplevel #0 [string map [list @ $scratch/] $script]} result]
    set code {}
    if {$status} {set code $::errorCode}
    puts [string map [list $scratch/ @] [list $label $status $result $code]]
}
proc make {name text} {
    set f [open $::scratch/$name w]
    puts -nonewline $f $text
    close $f
}
proc text {name} {
    set f [open $name]
    set text [read $f]
    close $f
    return $text
}
make a one
make b two!
file mkdir $scratch/d/e $scratch/empty
make d/x xx
make d/e/y yy

foreach {label script} {
    copy-alone           {file copy}
    copy-one             {file copy @a}
    copy-option          {file copy -foo @a @c}
    copy-option-only     {file copy -force @a}
    copy                 {file copy @a @c; text @c}
    copy-exists          {file copy @a @b}
    copy-force           {file copy -force @a @b; text @b}
    copy-missing         {file copy @nope @z}
    copy-into            {file copy @a @d; text @d/a}
    copy-into-exists     {file copy @a @d}
    copy-many            {file copy @a @c @empty; lsort [glob -directory @empty *]}
    copy-many-to-file    {file copy @a @c @b}
    copy-many-to-none    {file copy @a @c @none}
    copy-tree            {file copy @d @d2; list [text @d2/x] [text @d2/e/y]}
    copy-tree-into       {file copy @d @d2; text @d2/d/e/y}
    copy-tree-exists     {file copy @d @d2}
    copy-tree-force      {file copy -force @d @d2}
    copy-tree-onto-file  {file copy -force @d @a}
    copy-file-onto-tree  {file mkdir @z1/a; file copy -force @a @z1}
    copy-itself          {file copy @a @a}
    copy-itself-force    {file copy -force @a @a; text @a}
    copy-itself-respelt  {file copy @a @./a}
    copy-end-of-options  {file copy -- @a @q; text @q}
    copy-no-parent       {file copy @a @no/where}
    copy-empty-name      {file copy {} @x}
    copy-under-file      {file copy @a @a/b}
    copy-keeps-mode-time {
        file attributes @q -permissions 0751
        file mtime @q 4000
        file copy @q @q2
        list [file mtime @q2] [file attributes @q2 -permissions]
    }
    copy-keeps-tree-time {
        file attributes @d2 -permissions 0711
        file mtime @d2 5000
        file copy @d2 @d3
        list [file mtime @d3] [file attributes @d3 -permissions]
    }
    copy-over-read-only  {
        file attributes @q -permissions 0444
        file copy -force @a @q
        text @q
    }
    copy-link            {file link -symbolic @ln @a; file copy @ln @ln2; file type @ln2}
    copy-over-link       {
        make t target
        file link -symbolic @lt @t
        file copy -force @a @lt
        list [file type @lt] [text @t]
    }
    copy-through-link    {file link -symbolic @ld @d; file copy @t @ld; text @d/t}
    rename-one           {file rename @a}
    rename-option        {file rename -foo @a @c}
    rename               {file rename @c @c2; list [file exists @c] [text @c2]}
    rename-exists        {file rename @c2 @b}
    rename-force         {file rename -force @c2 @b; file exists @c2}
    rename-missing       {file rename @nope @z}
    rename-tree          {file rename @d3 @d4; list [file exists @d3] [text @d4/e/y]}
    rename-many          {
        make m1 1
        make m2 2
        file rename @m1 @m2 @empty
        lsort [glob -directory @empty *]
    }
    rename-many-to-file  {file rename @a @b @a}
    rename-into-itself   {file rename @d @d/new}
    rename-onto-inside   {file rename @d @d/e}
    rename-tree-to-file  {file rename -force @d4 @a}
    rename-file-to-tree  {make w 1; file mkdir @z2/w; file rename -force @w @z2}
    rename-no-parent     {file rename @a @no/where}
    rename-itself        {file rename @a @a}
    rename-itself-force  {file rename -force @a @a; text @a}
    rename-over-full     {file mkdir @z3/d; make z3/d/k 1; file rename -force @d @z3}
    rename-over-empty    {
        file mkdir @z4/n @n
        make n/k 1
        file rename -force @n @z4
        list [file exists @n] [text @z4/n/k]
    }
    rename-link          {file rename @ln2 @ln3; list [file type @ln3] [text @a]}
    mkdir-none           {file mkdir}
    mkdir-empty-name     {file mkdir {}}
    mkdir-many           {file mkdir @m/1 @m/2 @m/1; lsort [glob -directory @m *]}
    mkdir-file           {file mkdir @a}
    mkdir-under-file     {file mkdir @a/b/c}
    mkdir-through-link   {file mkdir @ld/new; file isdirectory @d/new}
    delete-full          {file delete @d}
    delete-denied        {
        file mkdir @locked/in
        file attributes @locked -permissions 0
        file delete -force @locked
        file exists @locked
    }
} {
    row $label $script
}
file delete -force $scratch
