import re,sys,pathlib
M=pathlib.Path('/home/user/w3369/tmp/tcllib-2.0/modules')
for l in open(sys.argv[1]):
    m=re.match(r'(\w+) (\S+?/\S+?):(\d+):\d+ \S+ refused .*?`(.*?)`',l)
    if not m or not re.match(sys.argv[2] if len(sys.argv)>2 else '.',l[len(m[1])+1:]): continue
    w=re.search(r'\((\S+), line (\d+)\)',l)
    if not w: continue
    f=M/m[2].split('/')[0]/w[1]
    t=f.read_text('utf-8','replace').split('\n') if f.exists() else ['?']*99999
    n=int(w[2]); kind='TEXT' if 'stands in a text' in l else 'LOOK' if 'looks up' in l else 'CELL' if 'same variable' in l else 'OTHER'
    print(m[1],m[2]+':'+m[3],m[4],kind,w[1]+':'+w[2],'|',t[n-1].strip()[:170])
