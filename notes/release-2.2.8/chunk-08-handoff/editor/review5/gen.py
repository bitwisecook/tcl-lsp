import sys
S=int(sys.argv[2]); k=sys.argv[1]
o=[]
for i in range(S):
    ring=f"; p{(i+1)%S} $l" if 'r' in k else (f"; p{i+1} $l" if 'c' in k and i<S-1 else "")
    af=f"; after 10 {{w{(i*7)%S} ::h{i}}}" if 'a' in k else ""
    so=f"; lsort -command cmp{i} $l" if 's' in k else ""
    ln=f"w{(i*7)%S} ::g{i}" if 'l' in k else "set x 1"
    o.append(f"proc cmp{i} {{a b}} {{incr ::n{i}; string compare $a $b}}\nproc w{i} {{n}} {{upvar 1 $n v; incr v}}\nproc p{i} {{l}} {{{ln}{af}{so}{ring}}}\n")
sys.stdout.write("".join(o))
